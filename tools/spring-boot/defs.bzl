load("@rules_java//java/common:java_info.bzl", "JavaInfo")

def _spring_boot_jar_impl(ctx):
    application = ctx.attr.application[JavaInfo].runtime_output_jars[0]
    libraries = [
        jar
        for jar in ctx.attr.runtime[JavaInfo].transitive_runtime_jars.to_list()
        if jar != application
    ]
    output = ctx.actions.declare_file(ctx.label.name + ".jar")
    args = ctx.actions.args()
    args.add(application)
    args.add(output)
    args.add(ctx.attr.main_class)
    args.add_all(libraries)
    ctx.actions.run(
        executable = ctx.executable._repackage,
        arguments = [args],
        inputs = [application] + libraries,
        outputs = [output],
        mnemonic = "SpringBootRepackage",
        progress_message = "Repackaging %{label} as a Spring Boot jar",
    )
    return [DefaultInfo(files = depset([output]))]

spring_boot_jar = rule(
    implementation = _spring_boot_jar_impl,
    attrs = {
        "application": attr.label(
            providers = [JavaInfo],
            mandatory = True,
        ),
        "main_class": attr.string(mandatory = True),
        "runtime": attr.label(
            providers = [JavaInfo],
            mandatory = True,
        ),
        "_repackage": attr.label(
            default = "//tools/spring-boot:repackage",
            executable = True,
            cfg = "exec",
        ),
    },
)
