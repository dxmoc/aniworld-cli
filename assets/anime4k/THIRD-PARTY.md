# Third-party shaders in this directory

The `Anime4K_*.glsl` files are unmodified third-party work, vendored so that
Anime4K needs no download step. They are not part of aniworld-cli:

| Origin | License |
|---|---|
| [bloc97/Anime4K](https://github.com/bloc97/Anime4K) | MIT |

Nothing here is patched. Replacing a file with a newer upstream one is safe as
long as the name stays the same, because `presets.json` refers to files by name
only. They are the files of the v4.0.1 release zip (`Anime4K_v4.0.zip`), byte for
byte. `presets.json` and `aniworld_anime4k.lua` are aniworld-cli's own (GPL).
