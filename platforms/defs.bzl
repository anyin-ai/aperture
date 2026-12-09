LINUX_FOR_HOST_CPU = select({
    "@platforms//cpu:aarch64": "//platforms:linux_arm64",
    "//conditions:default": "//platforms:linux_amd64",
})
