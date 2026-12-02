JAVACOPTS = [
    "-Werror",
    "-Xep:NullAway:ERROR",
    "-XepOpt:NullAway:AnnotatedPackages=ai.anyin.aperture",
]

JAVA_PLUGINS = ["//:nullaway"]

JUNIT5_RUNTIME = [
    "@maven//:org_junit_jupiter_junit_jupiter_engine",
    "@maven//:org_junit_platform_junit_platform_launcher",
    "@maven//:org_junit_platform_junit_platform_reporting",
]
