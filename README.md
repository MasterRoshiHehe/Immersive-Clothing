# Immersive Clothing

Keeps clothes out of the body and out of each other in **Leonida**, while the game runs. No edited clothes files: it works on
whatever she wears.

> **This is vibecoded.** All of the code was written by Claude (Anthropic's AI). MasterRoshiHehe decided what it should do
> and tried it in the game. No human has reviewed it line by line.

> **Not affiliated with the rightful copyright owners.** Unofficial, free fan project. The names and content of Leonida belong
> to their owners, who reserve all rights to them. No game files are included. Offline story mode only.

## What it does

- Skin no longer pokes through tops, dresses and skirts, and a shirt no longer pokes through the jacket over it.
- Tight tops run straight from breast to breast instead of sinking in between.
- Loose tops that end above the hips hang down from the breasts instead of folding in under them.
- Buckles, rings and buttons keep their size.
- **Top Size**: a worn top can be made smaller or bigger. The setting is in Immersive Bodies.
- Rests while the phone is out.

The contact between skin and cloth is solved with [Offset Geometric Contact](https://doi.org/10.1145/3731205), a method from a
2025 research paper. For speed it does less work per step than the paper describes. `iterations=10` and `parts=1` in the settings come closer and
cost about three times as much.

## You need

| What | Version |
|---|---|
| Leonida, Xbox Series version, running on PC through a runtime | **1.0.2.1** |
| [VISE](https://github.com/letilav0/VISE) | played on **1.0.0** and **1.2.0** |
| [Immersive Bodies](https://github.com/MasterRoshiHehe/Immersive-Bodies) | the version named in its release notes. The two share how Top Size works, so don't mix old and new |

## Install

1. Close the game.
2. Download the zip from this page's **Releases** and copy its `plugins` folder into your VISE folder (the folder with `vise_core.dll` in it).

The first start writes `plugins\ogc-cloth\ogc-cloth.ini`, with every setting explained in it. `enabled=0` switches the mod off while you play and gives
every piece its own shape back. To remove the mod, delete `plugins\ogc-cloth.asi`. The file keeps the mod's old name.

## Good to know

- Only Lucia's clothes are changed. Jason keeps his as the game has them. After you switch
  away from her, hers are put back in about 8 seconds.
- Everybody who wears the same piece as she does shows the same change.
- New in 0.3.11 and tested outside the game only so far: small tops that move in with her, and the fix for clothes that twitch or start over.
- Still wrong: some open jackets, vests and cardigans, some one-piece outfits, small patches of skin on a few strapless
  tops, and shirts that touch her arm while she moves.
- Up to 0.3.10 it often had to start over on a piece and sometimes gave up on an outfit. 0.3.11 should fix that, but it is not proven in the game yet.
- Up to 0.3.11 black spikes could show on her clothes when the camera cut to another view. 0.3.12 should fix that, also not proven in the game yet.
- Tops are changed in memory only. No game function is hooked and no file is written besides its own settings and log.

## Build

`cargo build --release --target x86_64-pc-windows-gnu` in `plugin`. `cargo test --release` in `ogc` and in `plugin` runs the tests. The scripts that need
pieces of the game's own files are not included.

## Credits

- **Anka He Chen, Jerry Hsu, Ziheng Liu, Miles Macklin, Yin Yang, Cem Yuksel**: *Offset Geometric Contact*, ACM Transactions on
  Graphics 44(4), SIGGRAPH 2025. This is an own implementation from the paper; their code is not in it.
- **fxceless**: [VICBBE](https://github.com/Fkuloff/VICBBE), where the code that finds the renderer comes from.
- **Modmee**: that code is a port of its `renderer_call.hpp`.
- **letilav0**: VISE.
- **Claude** (Anthropic): co-author, wrote the code.

GPL-3.0-or-later. See [LICENSE](LICENSE).
