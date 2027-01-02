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
- **Cloth physics** on Lucia's skirts, which swing with her steps, the cropped denim jacket, which moves like stiff denim, and
  the bath towel. You can add more, see below.
- Skirts, shorts and other bottoms can slide down and be pulled back up, and tops pull down to under the breasts
  ([Immersive Undress](https://github.com/MasterRoshiHehe/Immersive-Undress) uses this).
- Tops are in shape soon after a change, and remembered after a restart. Breasts keep their size under a jacket over a top.
- Rests while the phone is out.

The contact between skin and cloth is solved with [Offset Geometric Contact](https://doi.org/10.1145/3731205), a method from a
2025 research paper. For speed it does less work per step than the paper describes. `iterations=10` and `parts=1` in the settings come closer and
cost about three times as much.

## You need

| What | Version |
|---|---|
| Leonida, Xbox Series version, running on PC through a runtime | **1.0.2.1** |
| [VISE](https://github.com/letilav0/VISE) | made for **1.2.6** (earlier versions played on 1.0.0, 1.2.0 and 1.2.1) |
| [Immersive Bodies](https://github.com/MasterRoshiHehe/Immersive-Bodies) | the version named in its release notes. The two share how Top Size works, so don't mix old and new |

## Install

1. Close the game.
2. Download the zip from this page's **Releases** and copy its `plugins` folder into your VISE folder (the folder with `vise_core.dll` in it).

The first start writes `plugins\ogc-cloth\ogc-cloth.ini`, with every setting explained in it. `enabled=0` switches the mod off while you play and gives
every piece its own shape back. To remove the mod, delete `plugins\ogc-cloth.asi`. The file keeps the mod's old name.

## Cloth physics on more clothes

Make a text file `plugins\ogc-cloth\physics.txt`. Each line is one piece, and the mod reads the file again within two seconds after you save it:

```
wear skirtpencil_fr1_008 1902 1781 pleats often=1.4 most=0.13
wear jacketdenim_fr1_007 off
```

A line is the name of the piece, the number of points and faces of its middle mesh, a fabric (`pleats`, `denim`, `light`, `cotton` or `heavy`), and what
should be different from that fabric. `off` stops a piece from swinging. Every key is explained in
[plugin/src/physics.txt](plugin/src/physics.txt), the built-in list. Only `pleats` and `denim` have been seen in the game. `ogc-cloth.log` in the same folder
says which clothes swing and which lines are wrong. `swing=0` in `ogc-cloth.ini` turns all of it off.

## Good to know

- Only Lucia's clothes are changed, also while you play Jason and she is in view. Jason keeps his as the game has them.
- Everybody who wears the same piece as she does shows the same change.
- Still wrong: some open jackets, vests and cardigans, some one-piece outfits, small patches of skin on a few strapless
  tops, and shirts that touch her arm while she moves.
- Up to 0.3.10 it often had to start over on a piece and sometimes gave up on an outfit. That is rarer since 0.3.11, but it still happens.
- 0.3.116 and 0.3.78 are not confirmed in game. The towel and bikini changes since 0.3.21 are not confirmed in play.
- Number pad 3 is a test key: it slides a short skirt with physics down and up.
- Don't use 0.3.16: it stops working with a pleated skirt and a tight top.
- Tops are changed in memory only. No game function is hooked and no file is written besides its own settings and log.

## Bug report button (for testers)

A separate, optional download on the **Releases** page: `clip-report-tester-0.4.0.zip`. Copy its `plugins` folder into your VISE folder. In game, press
**Scroll Lock** when you see a bug and send the one file from `clip-reports\send-me\`. It holds a screenshot, what is worn, body
sliders, the settings and log ends of Immersive Bodies and Immersive Clothing, warnings from `vise.log`, and file sizes and checksums.
File paths, your Windows user name and computer name are removed from the text. Look at the screenshot before you send it: Discord or
Steam notes show in it. If your `ViceHook.ini` has `reload_key=145`, set it to `0` (145 is Scroll Lock).
Its source is in [Immersive Bodies](https://github.com/MasterRoshiHehe/Immersive-Bodies/tree/main/tools/clip-report).

## Build

`cargo build --release --target x86_64-pc-windows-gnu` in `plugin`. `cargo test --release` in `ogc` and in `plugin` runs the tests. The scripts that need
pieces of the game's own files are not included.

## Settings for mods by others

The version is the one it is played with. Others may work too. Close the game before you change an `.ini`.

| Mod | What happens | Settings |
|---|---|---|
| [Leonida Outfitters](https://github.com/SirReborn/leonida-outfitters) (2.3.3, version Immersive) | Its clothes are kept off her body like any other. Some one-piece costumes still go wrong. | Nothing for this mod. For Immersive Bodies: `no_filler=0`, `wear_anything=0` and `hide_body=1` in `WardrobeStudio.ini` |
| [OStimGTA](https://github.com/charleskleinman/OStimGTA) (6.0.1.2) | Its cloth fix and body physics work on the same hair, clothes and body. | In `OStimGTA.ini`: `enableBodyPhysics=false` and `hairClothFix=0` |

## Works together with

- **[Immersive Bodies](https://github.com/MasterRoshiHehe/Immersive-Bodies)**: They work out together where cloth and skin meet, and how a top in another size fits. Immersive Clothing needs Immersive Bodies. Update both together.

## My other Leonida mods

- [Immersive Bodies](https://github.com/MasterRoshiHehe/Immersive-Bodies): CBBE bodies with physics, soft breasts, muscles that grow and body presets
- [Open RaceMenu Port](https://github.com/MasterRoshiHehe/Open-RaceMenu-Port): a character editor and outfit menu
- [More Outfit Slots](https://github.com/MasterRoshiHehe/More-Outfit-Slots): more places to save outfits, on the phone
- [Immersive Keep Outfit](https://github.com/MasterRoshiHehe/Immersive-Keep-Outfit): she keeps her outfit after loading and after missions
- [Immersive Hair Growth](https://github.com/MasterRoshiHehe/Immersive-Hair-Growth): hair that grows with time
- [Immersive Gym Training](https://github.com/MasterRoshiHehe/Immersive-Gym-Training): each exercise trains its own muscles
- [Immersive Needs](https://github.com/MasterRoshiHehe/Immersive-Needs): hunger and thirst
- [Immersive Showers](https://github.com/MasterRoshiHehe/Immersive-Showers): a free camera in the shower, her own spoken lines, and a towel afterwards
- [Immersive Undress](https://github.com/MasterRoshiHehe/Immersive-Undress): clothes off and on in layers from the wheel, with animations
- [Immersive Shop Hours](https://github.com/MasterRoshiHehe/Immersive-Shop-Hours): shops close at night
- [Immersive Mod Wheel](https://github.com/MasterRoshiHehe/Immersive-Mod-Wheel): a MODS tab in the game's own wheel
- [Immersive Skate](https://github.com/MasterRoshiHehe/Immersive-Skate): Skate 3 skateboarding, with the board as a weapon too
- [Immersive OStim](https://github.com/MasterRoshiHehe/Immersive-OStimLeonida): OStimGTA with the game's own look and controls (adults only)

## Credits

- **Anka He Chen, Jerry Hsu, Ziheng Liu, Miles Macklin, Yin Yang, Cem Yuksel**: *Offset Geometric Contact*, ACM Transactions on
  Graphics 44(4), SIGGRAPH 2025. This is an own implementation from the paper; their code is not in it.
- **A friend of MasterRoshiHehe**: three bikini fixes (0.3.25).
- **fxceless**: [VICBBE](https://github.com/Fkuloff/VICBBE), where the code that finds the renderer comes from.
- **Modmee**: that code is a port of its `renderer_call.hpp`.
- **letilav0**: VISE.
- **Claude** (Anthropic): co-author, wrote the code.

GPL-3.0-or-later. See [LICENSE](LICENSE).
