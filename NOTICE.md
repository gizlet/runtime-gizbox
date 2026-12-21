# Third-Party Notices (`io.gizlet.runtime-gizbox`)

`io.gizlet.runtime-gizbox` is licensed under the MIT License (see `LICENSE`).

This binary statically incorporates the following open-source libraries:

- **gizlet/game-kit** (`game-kit-gfx`, `game-kit-host`, `game-kit-pack`) — MIT License
- **Lua 5.4** (vendored via `mlua`) — MIT License (Copyright © 1994–2024 Lua.org, PUC-Rio)
- **gltf** — MIT / Apache-2.0
- **image** — MIT / Apache-2.0
- **serde / serde_json** — MIT / Apache-2.0
- **zip / flate2** — MIT / Apache-2.0

At runtime on Gizlet OS, `runtime-gizbox` dynamically links only Gizlet OS Runtime 1 system libraries (`libc`, `libm`, `libgcc_s`, and `dlopen`ed `libSDL2-2.0.so.0` / Mesa EGL & GLES3 / ALSA / PipeWire).
