use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::process::Command;

use crate::error::{Error, Result};
use crate::spec_dir::{SPECS, SpecDir};

const REPO_ENV_VARS: [&str; 6] = [
    "GIT_DIR",
    "GIT_WORK_TREE",
    "GIT_COMMON_DIR",
    "GIT_INDEX_FILE",
    "GIT_OBJECT_DIRECTORY",
    "GIT_ALTERNATE_OBJECT_DIRECTORIES",
];

fn git_command(root: &Path, args: &[&str]) -> Command {
    let mut command = Command::new("git");
    command.args(args).current_dir(root);
    for var in REPO_ENV_VARS {
        command.env_remove(var);
    }
    command
}

pub fn run(root: &Path, args: &[&str]) -> Result<String> {
    let output = git_command(root, args)
        .output()
        .map_err(|error| Error::new(format!("cannot run git: {error}")))?;
    if !output.status.success() {
        return Err(Error::new(format!(
            "git {} failed: {}",
            args.join(" "),
            String::from_utf8_lossy(&output.stderr).trim()
        )));
    }
    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

pub fn succeeds(root: &Path, args: &[&str]) -> bool {
    git_command(root, args)
        .output()
        .is_ok_and(|output| output.status.success())
}

pub fn resolve(root: &Path, reference: &str) -> Result<String> {
    Ok(run(
        root,
        &["rev-parse", "--verify", &format!("{reference}^{{commit}}")],
    )?
    .trim()
    .to_owned())
}

pub fn default_base(root: &Path) -> String {
    trusted_default_base(root).unwrap_or("HEAD").to_owned()
}

pub fn trusted_default_base(root: &Path) -> Option<&'static str> {
    ["origin/main", "main"].into_iter().find(|candidate| {
        succeeds(
            root,
            &["rev-parse", "--verify", &format!("{candidate}^{{commit}}")],
        )
    })
}

pub fn trusted_base(root: &Path, base: Option<&str>) -> Result<Option<String>> {
    let reference = match base {
        Some(reference) => reference,
        None => match trusted_default_base(root) {
            Some(reference) => reference,
            None => return Ok(None),
        },
    };
    Ok(Some(
        run(root, &["merge-base", "HEAD", reference])?
            .trim()
            .to_owned(),
    ))
}

pub fn is_shallow(root: &Path) -> Result<bool> {
    Ok(run(root, &["rev-parse", "--is-shallow-repository"])?.trim() == "true")
}

pub fn base_locked_specs(root: &Path, base: &str) -> Result<Vec<String>> {
    let output = run(
        root,
        &["ls-tree", "-r", "--name-only", "-z", base, "--", "specs"],
    )?;
    let mut specs = Vec::new();
    for path in nul_paths(&output) {
        let mut parts = path.split('/');
        if parts.next() == Some("specs")
            && let Some(folder) = parts.next()
            && parts.next() == Some("acceptance.lock")
            && parts.next().is_none()
            && SpecDir::parse(folder).is_some()
            && !specs.iter().any(|existing| existing == folder)
        {
            specs.push(folder.to_owned());
        }
    }
    specs.sort();
    Ok(specs)
}

pub fn is_ancestor(root: &Path, ancestor: &str, descendant: &str) -> bool {
    succeeds(root, &["merge-base", "--is-ancestor", ancestor, descendant])
}

pub fn last_commit_touching(root: &Path, rev: &str, path: &str) -> Result<Option<String>> {
    let out = run(
        root,
        &[
            "--literal-pathspecs",
            "log",
            "-n",
            "1",
            "--format=%H",
            rev,
            "--",
            path,
        ],
    )?;
    let sha = out.trim();
    Ok((!sha.is_empty()).then(|| sha.to_owned()))
}

pub fn tree_paths(root: &Path, rev: &str) -> Result<Vec<String>> {
    Ok(nul_paths(&run(
        root,
        &["ls-tree", "-r", "--name-only", "-z", rev],
    )?))
}

pub fn specs_at(root: &Path, rev: &str) -> Result<Vec<SpecDir>> {
    let output = run(
        root,
        &["ls-tree", "-r", "--name-only", "-z", rev, "--", SPECS],
    )?;
    let mut specs: BTreeSet<SpecDir> = BTreeSet::new();
    for path in nul_paths(&output) {
        let mut parts = path.split('/');
        if parts.next() == Some(SPECS)
            && let Some(folder) = parts.next()
            && parts.next().is_some()
            && let Some(dir) = SpecDir::parse(folder)
        {
            specs.insert(dir);
        }
    }
    Ok(specs.into_iter().collect())
}

pub fn file_exists(root: &Path, rev: &str, path: &str) -> bool {
    let spec = format!("{rev}:{path}");
    succeeds(root, &["cat-file", "-e", &spec])
        && run(root, &["cat-file", "-t", &spec]).is_ok_and(|kind| kind.trim() == "blob")
}

pub fn show_file(root: &Path, rev: &str, path: &str) -> Result<Option<String>> {
    let spec = format!("{rev}:{path}");
    if !succeeds(root, &["cat-file", "-e", &spec]) {
        return Ok(None);
    }
    Ok(Some(run(root, &["show", &spec])?))
}

pub fn diff_paths_between(root: &Path, from: &str, to: &str) -> Result<Vec<String>> {
    Ok(nul_paths(&run(
        root,
        &["diff", "--name-only", "--no-renames", "-z", from, to],
    )?))
}

pub fn dirty_paths(root: &Path) -> Result<Vec<String>> {
    let mut paths: BTreeSet<String> = BTreeSet::new();
    for staged in nul_paths(&run(
        root,
        &[
            "diff",
            "--cached",
            "--name-only",
            "--no-renames",
            "-z",
            "HEAD",
        ],
    )?) {
        paths.insert(staged);
    }
    for unstaged in nul_paths(&run(root, &["diff", "--name-only", "--no-renames", "-z"])?) {
        paths.insert(unstaged);
    }
    for untracked in nul_paths(&run(
        root,
        &["ls-files", "--others", "--exclude-standard", "-z"],
    )?) {
        paths.insert(untracked);
    }
    Ok(paths.into_iter().collect())
}

pub struct DetachedWorktree {
    root: PathBuf,
    _parent: tempfile::TempDir,
    worktree: PathBuf,
}

impl DetachedWorktree {
    pub fn at(root: &Path, rev: &str) -> Result<Self> {
        let parent = tempfile::Builder::new()
            .prefix("aperture-snapshot-")
            .tempdir()
            .map_err(|error| {
                Error::new(format!(
                    "cannot allocate private snapshot worktree parent directory: {error}"
                ))
            })?;
        let hooks = format!("core.hooksPath={}", parent.path().display());
        let worktree = parent.path().join("worktree");
        let snapshot = Self {
            root: root.to_path_buf(),
            _parent: parent,
            worktree,
        };
        let path = snapshot.worktree.to_string_lossy().into_owned();
        run(
            &snapshot.root,
            &[
                "-c", &hooks, "worktree", "add", "--force", "--detach", &path, rev,
            ],
        )?;
        Ok(snapshot)
    }

    pub fn path(&self) -> &Path {
        &self.worktree
    }

    fn remove(&self) {
        if self.worktree.exists() {
            let path = self.worktree.to_string_lossy().into_owned();
            let _ = run(&self.root, &["worktree", "remove", "--force", &path]);
        }
    }
}

impl Drop for DetachedWorktree {
    fn drop(&mut self) {
        self.remove();
    }
}

pub fn merge_base(root: &Path, base: Option<&str>) -> Result<String> {
    merge_base_between(root, "HEAD", base)
}

pub fn merge_base_between(root: &Path, head: &str, base: Option<&str>) -> Result<String> {
    let base = base.map_or_else(
        || trusted_default_base(root).unwrap_or(head).to_owned(),
        str::to_owned,
    );
    Ok(run(root, &["merge-base", head, &base])?.trim().to_owned())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Commit {
    pub sha: String,
    pub subject: String,
    pub trailers: Vec<(String, String)>,
}

impl Commit {
    pub fn short(&self) -> &str {
        &self.sha[..self.sha.len().min(12)]
    }

    pub fn trailer(&self, key: &str) -> Option<&str> {
        self.trailers
            .iter()
            .rev()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, value)| value.as_str())
    }
}

pub fn commits(root: &Path, range: &str) -> Result<Vec<Commit>> {
    let log = run(
        root,
        &[
            "log",
            "--reverse",
            "--format=%H%x1f%s%x1f%(trailers:only,unfold)%x1e",
            range,
        ],
    )?;
    Ok(log
        .split('\x1e')
        .filter_map(|record| {
            let mut fields = record.trim_start_matches('\n').splitn(3, '\x1f');
            let sha = fields.next()?.trim().to_owned();
            if sha.is_empty() {
                return None;
            }
            let subject = fields.next().unwrap_or_default().to_owned();
            let trailers = fields
                .next()
                .unwrap_or_default()
                .lines()
                .filter_map(|line| {
                    let (key, value) = line.split_once(':')?;
                    Some((key.trim().to_owned(), value.trim().to_owned()))
                })
                .collect();
            Some(Commit {
                sha,
                subject,
                trailers,
            })
        })
        .collect())
}

fn parent_count(root: &Path, sha: &str) -> Result<usize> {
    let line = run(root, &["rev-list", "--parents", "-n", "1", sha])?;
    let mut parts = line.split_whitespace();
    if parts.next().is_none() {
        return Err(Error::new(format!(
            "cannot inspect parents of commit {sha}: git rev-list returned no commit"
        )));
    }
    Ok(parts.count())
}

fn nul_paths(output: &str) -> Vec<String> {
    output
        .split('\0')
        .filter(|path| !path.is_empty())
        .map(str::to_owned)
        .collect()
}

fn remerge_diff_error(error: Error) -> Error {
    Error::new(format!(
        "{error}; inspecting two-parent merge commits requires Git 2.36 or newer (`--remerge-diff`; run `aperture dev doctor` to check your Git version)"
    ))
}

pub fn changed_paths(root: &Path, sha: &str) -> Result<Vec<String>> {
    match parent_count(root, sha)? {
        0 | 1 => Ok(nul_paths(&run(
            root,
            &[
                "diff-tree",
                "--root",
                "--no-commit-id",
                "--name-only",
                "-r",
                "--no-renames",
                "-z",
                sha,
            ],
        )?)),
        2 => run(
            root,
            &[
                "show",
                "--remerge-diff",
                "--name-only",
                "--no-renames",
                "--format=",
                "-z",
                sha,
            ],
        )
        .map(|output| nul_paths(&output))
        .map_err(remerge_diff_error),
        parents => Err(Error::new(format!(
            "commit {sha} has {parents} parents; changed_paths only supports root, single-parent, and two-parent merge commits"
        ))),
    }
}

pub fn diff_paths(root: &Path, base: &str) -> Result<Vec<String>> {
    Ok(nul_paths(&run(
        root,
        &["diff", "--name-only", "--no-renames", "-z", base, "HEAD"],
    )?))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DiffLine {
    pub path: String,
    pub line: usize,
    pub text: String,
    pub added: bool,
}

pub fn diff_lines(root: &Path, base: &str) -> Result<Vec<DiffLine>> {
    diff_lines_between(root, base, "HEAD")
}

pub fn diff_lines_between(root: &Path, from: &str, to: &str) -> Result<Vec<DiffLine>> {
    let mut lines = Vec::new();
    for path in diff_paths_between(root, from, to)? {
        let patch = run(
            root,
            &[
                "--literal-pathspecs",
                "-c",
                "core.quotePath=false",
                "diff",
                "--no-color",
                "--no-ext-diff",
                "--no-textconv",
                "--text",
                "--no-renames",
                "-U0",
                from,
                to,
                "--",
                &path,
            ],
        )?;
        parse_file_diff(&path, &patch, &mut lines);
    }
    Ok(lines)
}

fn parse_file_diff(path: &str, patch: &str, lines: &mut Vec<DiffLine>) {
    let mut in_hunk = false;
    let mut old_line = 0;
    let mut new_line = 0;
    for line in patch.lines() {
        if let Some(header) = line.strip_prefix("@@ ") {
            let mut parts = header.split_whitespace();
            old_line = hunk_start(parts.next().unwrap_or_default());
            new_line = hunk_start(parts.next().unwrap_or_default());
            in_hunk = true;
        } else if !in_hunk {
            continue;
        } else if line.starts_with("diff --git ") {
            in_hunk = false;
        } else if let Some(text) = line.strip_prefix('+') {
            lines.push(DiffLine {
                path: path.to_owned(),
                line: new_line,
                text: text.to_owned(),
                added: true,
            });
            new_line += 1;
        } else if let Some(text) = line.strip_prefix('-') {
            lines.push(DiffLine {
                path: path.to_owned(),
                line: old_line,
                text: text.to_owned(),
                added: false,
            });
            old_line += 1;
        } else if line.starts_with(' ') {
            old_line += 1;
            new_line += 1;
        }
    }
}

fn unquote_git_path(raw: &str) -> String {
    let Some(inner) = raw.strip_prefix('"').and_then(|s| s.strip_suffix('"')) else {
        return raw.to_owned();
    };
    let bytes = inner.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'\\' && i + 1 < bytes.len() {
            match bytes[i + 1] {
                b'n' => {
                    out.push(b'\n');
                    i += 2;
                }
                b'r' => {
                    out.push(b'\r');
                    i += 2;
                }
                b't' => {
                    out.push(b'\t');
                    i += 2;
                }
                b'"' => {
                    out.push(b'"');
                    i += 2;
                }
                b'\\' => {
                    out.push(b'\\');
                    i += 2;
                }
                b'0'..=b'3' if i + 3 < bytes.len() => {
                    if let Ok(octal) = std::str::from_utf8(&bytes[i + 1..i + 4])
                        && let Ok(val) = u8::from_str_radix(octal, 8)
                    {
                        out.push(val);
                        i += 4;
                        continue;
                    }
                    out.push(bytes[i + 1]);
                    i += 2;
                }
                other => {
                    out.push(other);
                    i += 2;
                }
            }
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).unwrap_or_else(|_| raw.to_owned())
}

pub fn parse_diff(diff: &str) -> Vec<DiffLine> {
    let mut lines = Vec::new();
    let mut path = String::new();
    let mut in_hunk = false;
    let mut old_line = 0;
    let mut new_line = 0;
    for line in diff.lines() {
        if line.starts_with("diff --git ") {
            path.clear();
            in_hunk = false;
        } else if !in_hunk && let Some(target) = line.strip_prefix("+++ ") {
            let unquoted = unquote_git_path(target.strip_suffix('\t').unwrap_or(target));
            if let Some(target) = unquoted.strip_prefix("b/") {
                target.clone_into(&mut path);
            }
        } else if !in_hunk && let Some(source) = line.strip_prefix("--- ") {
            let unquoted = unquote_git_path(source.strip_suffix('\t').unwrap_or(source));
            if let Some(source) = unquoted.strip_prefix("a/") {
                source.clone_into(&mut path);
            }
        } else if let Some(header) = line.strip_prefix("@@ ") {
            let mut parts = header.split_whitespace();
            old_line = hunk_start(parts.next().unwrap_or_default());
            new_line = hunk_start(parts.next().unwrap_or_default());
            in_hunk = true;
        } else if !in_hunk {
            continue;
        } else if let Some(text) = line.strip_prefix('+') {
            lines.push(DiffLine {
                path: path.clone(),
                line: new_line,
                text: text.to_owned(),
                added: true,
            });
            new_line += 1;
        } else if let Some(text) = line.strip_prefix('-') {
            lines.push(DiffLine {
                path: path.clone(),
                line: old_line,
                text: text.to_owned(),
                added: false,
            });
            old_line += 1;
        } else if line.starts_with(' ') {
            old_line += 1;
            new_line += 1;
        }
    }
    lines
}

fn hunk_start(range: &str) -> usize {
    range
        .trim_start_matches(['-', '+'])
        .split(',')
        .next()
        .and_then(|start| start.parse().ok())
        .unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const DIFF: &str = "diff --git a/x.ts b/x.ts\nindex 1..2 100644\n--- a/x.ts\n+++ b/x.ts\n@@ -3,2 +3,3 @@ fn\n-old one\n-old two\n+new one\n+new two\n+new three\ndiff --git a/gone.ts b/gone.ts\n--- a/gone.ts\n+++ /dev/null\n@@ -1 +0,0 @@\n-bye\n";

    #[test]
    fn context_lines_advance_both_old_and_new_line_numbers() {
        let diff = concat!(
            "diff --git a/src/lib.rs b/src/lib.rs\n",
            "--- a/src/lib.rs\n",
            "+++ b/src/lib.rs\n",
            "@@ -10,6 +10,7 @@ fn demo()\n",
            " ctx1\n",
            " ctx2\n",
            "-removed\n",
            " ctx3\n",
            "+added1\n",
            "+added2\n",
            " ctx4\n",
        );
        let parsed = parse_diff(diff);
        assert_eq!(
            parsed,
            [
                DiffLine {
                    path: "src/lib.rs".into(),
                    line: 12,
                    text: "removed".into(),
                    added: false,
                },
                DiffLine {
                    path: "src/lib.rs".into(),
                    line: 13,
                    text: "added1".into(),
                    added: true,
                },
                DiffLine {
                    path: "src/lib.rs".into(),
                    line: 14,
                    text: "added2".into(),
                    added: true,
                },
            ]
        );
        let mut from_file = Vec::new();
        parse_file_diff("src/lib.rs", diff, &mut from_file);
        assert_eq!(from_file, parsed);
    }

    #[test]
    fn remerge_diff_error_names_git_2_36_and_doctor() {
        let err = remerge_diff_error(Error::new("git show --remerge-diff failed"));
        let msg = err.to_string();
        assert!(msg.contains("Git 2.36"), "{msg}");
        assert!(msg.contains("aperture dev doctor"), "{msg}");
    }

    #[test]
    fn diff_lines_carry_their_line_numbers() {
        let lines = parse_diff(DIFF);
        assert_eq!(
            lines[0],
            DiffLine {
                path: "x.ts".into(),
                line: 3,
                text: "old one".into(),
                added: false
            }
        );
        assert_eq!(lines[4].line, 5);
        assert!(lines[4].added);
        assert_eq!(lines[5].path, "gone.ts");
        assert_eq!(lines[5].text, "bye");
    }

    fn git_in(root: &Path, args: &[&str]) -> String {
        let mut all = vec![
            "-c",
            "user.name=t",
            "-c",
            "user.email=t@localhost",
            "-c",
            "commit.gpgsign=false",
        ];
        all.extend_from_slice(args);
        run(root, &all).unwrap().trim().to_owned()
    }

    fn write_file(root: &Path, rel: &str, contents: &str) {
        let path = root.join(rel);
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent).unwrap();
        }
        std::fs::write(path, contents).unwrap();
    }

    #[test]
    fn changed_paths_covers_root_ordinary_and_remerge_commits() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git_in(root, &["init", "--quiet", "--initial-branch=main"]);
        write_file(root, "shared.txt", "base\n");
        write_file(root, "keep.txt", "keep\n");
        write_file(root, "dir/with space.txt", "v1\n");
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "root"]);
        let root_sha = git_in(root, &["rev-parse", "HEAD"]);
        assert_eq!(
            changed_paths(root, &root_sha).unwrap(),
            ["dir/with space.txt", "keep.txt", "shared.txt"]
        );

        git_in(root, &["checkout", "--quiet", "-b", "feature"]);
        write_file(root, "feature.txt", "feat\n");
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "feat"]);
        let feat_sha = git_in(root, &["rev-parse", "HEAD"]);
        assert_eq!(changed_paths(root, &feat_sha).unwrap(), ["feature.txt"]);

        git_in(root, &["checkout", "--quiet", "main"]);
        write_file(root, "upstream.txt", "main\n");
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "upstream"]);

        git_in(root, &["checkout", "--quiet", "feature"]);
        git_in(
            root,
            &["merge", "--quiet", "--no-ff", "main", "-m", "clean"],
        );
        let clean_merge = git_in(root, &["rev-parse", "HEAD"]);
        assert!(changed_paths(root, &clean_merge).unwrap().is_empty());

        git_in(root, &["checkout", "--quiet", "main"]);
        write_file(root, "shared.txt", "from-main\n");
        git_in(root, &["commit", "--quiet", "-am", "main shared"]);

        git_in(root, &["checkout", "--quiet", "feature"]);
        write_file(root, "shared.txt", "from-feature\n");
        git_in(root, &["commit", "--quiet", "-am", "feature shared"]);
        assert!(!succeeds(root, &["merge", "--no-commit", "main"]));
        write_file(root, "shared.txt", "resolved\n");
        write_file(root, "quality/roles.yaml", "tampered: true\n");
        std::fs::remove_file(root.join("keep.txt")).unwrap();
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "manual merge"]);
        let manual_merge = git_in(root, &["rev-parse", "HEAD"]);
        assert_eq!(
            changed_paths(root, &manual_merge).unwrap(),
            ["keep.txt", "quality/roles.yaml", "shared.txt"]
        );

        git_in(root, &["checkout", "--quiet", "-b", "b2", &root_sha]);
        write_file(root, "b2.txt", "2\n");
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "b2"]);
        git_in(root, &["checkout", "--quiet", "-b", "b3", &root_sha]);
        write_file(root, "b3.txt", "3\n");
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "b3"]);
        git_in(root, &["checkout", "--quiet", "main"]);
        git_in(root, &["merge", "--quiet", "b2", "b3", "-m", "octopus"]);
        let octopus = git_in(root, &["rev-parse", "HEAD"]);
        let error = changed_paths(root, &octopus).unwrap_err().to_string();
        assert!(error.contains("3 parents"), "{error}");
        assert!(changed_paths(root, "0000000000000000000000000000000000000000").is_err());
    }

    #[test]
    fn diff_paths_and_lines_preserve_special_filenames_across_consecutive_files() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git_in(root, &["init", "--quiet", "--initial-branch=main"]);
        write_file(root, "base.ts", "export const a = 1;\n");
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "base"]);
        let base = git_in(root, &["rev-parse", "HEAD"]);

        let special_files = [
            ("src/café.ts", "export const cafe = 1;\n"),
            ("src/tab\t\"quote\".ts", "export const q = 2;\n"),
            ("src/a\t*.ts", "export const star = 5;\n"),
            ("src/a\tb.ts", "export const b = 6;\n"),
            ("src/line1\nline2.ts", "export const nl = 3;\n"),
            ("src/plain.ts", "export const plain = 4;\n"),
        ];
        for (rel, body) in special_files {
            write_file(root, rel, body);
        }
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "special files"]);

        let paths = diff_paths(root, &base).unwrap();
        for (rel, _) in special_files {
            assert!(
                paths.iter().any(|p| p == rel),
                "missing {rel:?} in {paths:?}"
            );
        }
        let lines = diff_lines(root, &base).unwrap();
        for (rel, body) in special_files {
            assert!(
                lines.iter().any(|line| line.path == rel
                    && line.added
                    && line.line == 1
                    && line.text == body.trim_end()),
                "missing diff line for {rel:?} in {lines:?}"
            );
        }

        let quoted_diff = "diff --git \"a/caf\\303\\251.ts\" \"b/caf\\303\\251.ts\"\n--- /dev/null\n+++ \"b/caf\\303\\251.ts\"\n@@ -0,0 +1 @@\n+hello\n";
        let parsed = parse_diff(quoted_diff);
        assert_eq!(parsed.len(), 1);
        assert_eq!(parsed[0].path, "café.ts");
        assert_eq!(parsed[0].text, "hello");
    }

    #[test]
    fn git_invocations_isolate_repo_selection_env_vars_between_fixtures() {
        let dir = tempfile::tempdir().unwrap();
        let repo_a = dir.path().join("repo-a");
        let repo_b = dir.path().join("repo-b");
        std::fs::create_dir_all(&repo_a).unwrap();
        std::fs::create_dir_all(&repo_b).unwrap();
        git_in(&repo_a, &["init", "--quiet", "--initial-branch=main"]);
        git_in(&repo_b, &["init", "--quiet", "--initial-branch=main"]);
        write_file(&repo_a, "only-a.txt", "a\n");
        write_file(&repo_b, "only-b.txt", "b\n");
        git_in(&repo_a, &["add", "--all"]);
        git_in(&repo_a, &["commit", "--quiet", "-m", "a"]);
        git_in(&repo_b, &["add", "--all"]);
        git_in(&repo_b, &["commit", "--quiet", "-m", "b"]);

        let top_a = std::fs::canonicalize(
            run(&repo_a, &["rev-parse", "--show-toplevel"])
                .unwrap()
                .trim(),
        )
        .unwrap();
        let top_b = std::fs::canonicalize(
            run(&repo_b, &["rev-parse", "--show-toplevel"])
                .unwrap()
                .trim(),
        )
        .unwrap();
        assert_eq!(top_a, std::fs::canonicalize(&repo_a).unwrap());
        assert_eq!(top_b, std::fs::canonicalize(&repo_b).unwrap());
        assert_ne!(top_a, top_b);

        let mut cmd = git_command(&repo_b, &["rev-parse", "--show-toplevel"]);
        let env_set: std::collections::BTreeMap<_, _> = cmd.get_envs().collect();
        for var in REPO_ENV_VARS {
            assert_eq!(env_set.get(std::ffi::OsStr::new(var)), Some(&None));
        }
        let out = cmd.output().unwrap();
        assert!(out.status.success());
        let resolved = std::fs::canonicalize(String::from_utf8_lossy(&out.stdout).trim()).unwrap();
        assert_eq!(resolved, top_b);
    }

    #[test]
    fn dirty_paths_detects_staged_edit_even_when_working_tree_matches_head() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git_in(root, &["init", "--quiet", "--initial-branch=main"]);
        write_file(root, "spec.md", "v1\n");
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "init"]);
        assert!(dirty_paths(root).unwrap().is_empty());

        write_file(root, "spec.md", "v2\n");
        git_in(root, &["add", "spec.md"]);
        write_file(root, "spec.md", "v1\n");
        assert_eq!(dirty_paths(root).unwrap(), ["spec.md"]);
    }

    #[test]
    fn detached_worktree_isolates_reads_from_live_head_and_cleans_up() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git_in(root, &["init", "--quiet", "--initial-branch=main"]);
        write_file(root, "spec.md", "v1\n");
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "first"]);
        let first = resolve(root, "HEAD").unwrap();

        let snapshot = DetachedWorktree::at(root, &first).unwrap();
        let snapshot_path = snapshot.path().to_path_buf();

        write_file(root, "spec.md", "v2\n");
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "second"]);
        let second = resolve(root, "HEAD").unwrap();
        assert_ne!(first, second);

        assert_eq!(resolve(&snapshot_path, "HEAD").unwrap(), first);
        assert_eq!(
            std::fs::read_to_string(snapshot_path.join("spec.md")).unwrap(),
            "v1\n"
        );

        drop(snapshot);
        assert!(!snapshot_path.exists());
        let list = run(root, &["worktree", "list", "--porcelain"]).unwrap();
        assert_eq!(list.matches("worktree ").count(), 1, "{list}");
    }

    #[test]
    fn diff_lines_forces_text_when_gitattributes_disables_diff() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        git_in(root, &["init", "--quiet", "--initial-branch=main"]);
        write_file(root, "src/lib.rs", "pub fn ok() -> bool { true }\n");
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "base"]);
        let base = git_in(root, &["rev-parse", "HEAD"]);

        write_file(root, ".gitattributes", "*.rs -diff\n");
        write_file(root, "src/lib.rs", "pub fn ok() -> bool { cfg!(test) }\n");
        git_in(root, &["add", "--all"]);
        git_in(root, &["commit", "--quiet", "-m", "disable rs diff"]);

        let lines = diff_lines(root, &base).unwrap();
        assert!(
            lines.iter().any(|line| {
                line.path == "src/lib.rs"
                    && !line.added
                    && line.line == 1
                    && line.text == "pub fn ok() -> bool { true }"
            }),
            "missing removed line in {lines:?}"
        );
        assert!(
            lines.iter().any(|line| {
                line.path == "src/lib.rs"
                    && line.added
                    && line.line == 1
                    && line.text == "pub fn ok() -> bool { cfg!(test) }"
            }),
            "missing added line in {lines:?}"
        );
    }
}
