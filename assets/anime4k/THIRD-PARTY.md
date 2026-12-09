# Third-party work

The `Anime4K_*.glsl` shaders (in `assets/anime4k/` of the source, built into the
binary) are unmodified third-party work, vendored so that Anime4K needs no
download step. The release archives also ship the official fzf binary next to
aniworld-cli. Neither is part of aniworld-cli:

| What | Origin | License |
|---|---|---|
| `Anime4K_*.glsl` | [bloc97/Anime4K](https://github.com/bloc97/Anime4K) | MIT |
| `fzf`, `fzf.exe` (release archives) | [junegunn/fzf](https://github.com/junegunn/fzf), official release build | MIT, see `LICENSE-fzf` |

Nothing here is patched. Replacing a shader with a newer upstream one is safe as
long as the name stays the same, because `presets.json` refers to files by name
only. They are the files of the v4.0.1 release zip (`Anime4K_v4.0.zip`), byte for
byte. `presets.json` and `aniworld_anime4k.lua` are aniworld-cli's own (GPL).
