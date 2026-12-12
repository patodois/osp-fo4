# Third-party attribution

## Material Editor / MaterialLib

`fo4-material` is an attributed Rust port of the binary layout in
[ousnius/Material-Editor](https://github.com/ousnius/Material-Editor),
`MaterialLib/BaseMaterialFile.cs`, `BGSM.cs`, and `BGEM.cs`, at commit
`21411873f17454a2442d6785d533499e14c63adb`.
The following MIT notice applies to that attributed material. The Rust bounds,
borrowing, diagnostics, IEEE preservation, tests and VFS integration are local work.

```text
The MIT License

Copyright (c) 2018 ousnius

Permission is hereby granted, free of charge, to any person obtaining a copy
of this software and associated documentation files (the "Software"), to deal
in the Software without restriction, including without limitation the rights
to use, copy, modify, merge, publish, distribute, sublicense, and/or sell
copies of the Software, and to permit persons to whom the Software is
furnished to do so, subject to the following conditions:

The above copyright notice and this permission notice shall be included in
all copies or substantial portions of the Software.

THE SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND, EXPRESS OR
IMPLIED, INCLUDING BUT NOT LIMITED TO THE WARRANTIES OF MERCHANTABILITY,
FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT. IN NO EVENT SHALL THE
AUTHORS OR COPYRIGHT HOLDERS BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER
LIABILITY, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING FROM,
OUT OF OR IN CONNECTION WITH THE SOFTWARE OR THE USE OR OTHER DEALINGS IN
THE SOFTWARE.
```

## Ruffle's `swf` crate

`fo4-ui` depends on the `swf` crate, version 0.4.0, published on crates.io by
the Ruffle project (<https://ruffle.rs>, repository
<https://github.com/ruffle-rs/ruffle>), licensed MIT OR Apache-2.0. It parses
the interface movies' tags, shapes, texts, fonts, sprites and the AVM2 (ABC)
blocks; `fo4-ui` calls it as a dependency with its default features off (no
zlib or LZMA of its own: compressed bodies are inflated by `fo4_core::zlib`
under the reader's caps). No Ruffle source is copied into this repository;
Ruffle's public documentation is the only other Ruffle material consulted.
Its transitive packages are listed in the table below with the others.

## The viewer's thread clock

The GPU viewer (`apps/fo4-view`, its own workspace) depends directly, on
Unix targets, on the `rustix` crate, version 1.1.6 as locked, published on
crates.io by the Bytecode Alliance project, licensed Apache-2.0 WITH
LLVM-exception OR Apache-2.0 OR MIT. It reads the play data thread's CPU
clock (`clock_gettime` with the thread CPU-time clock) through its safe
interface, with its default features off and `std` and `time` on. It was
already in the viewer's lock through the window crates; no source of it is
copied into this repository.

## The viewer's pad

The GPU viewer (`apps/fo4-view`, its own workspace) depends, only with its
optional feature `pad` (off by default; `--play-pad`), on the `gip-pad`
crate, version 0.4.0, published on crates.io by the repository's owner
(repository <https://github.com/patodois/gip-pad>), licensed MIT OR
Apache-2.0. It reads a GIP pad over USB on its own thread through its
public interface (`PadReader::spawn`, `PadReader::spawn_without_reset`,
`latest`, `last_error`, `stick`, `Pad`'s fields and the `BUTTONS` table, by
name); only its published documentation was read, and no source of it is
copied into this repository. With it, these packages are new in the
viewer's lock (versions and declared licenses from offline locked Cargo
metadata):

| Package | Version | Declared license |
| --- | --- | --- |
| anyhow | 1.0.105 | MIT OR Apache-2.0 |
| core-foundation | 0.10.1 | MIT OR Apache-2.0 |
| gip-pad | 0.4.0 | MIT OR Apache-2.0 |
| io-kit-sys | 0.5.0 | MIT OR Apache-2.0 |
| mach2 | 0.5.0 | BSD-2-Clause OR MIT OR Apache-2.0 |
| nusb | 0.2.9 | Apache-2.0 OR MIT |

The rest of its dependency tree was already in the viewer's lock through
the window crates, every one under a permissive license (MIT, Apache-2.0,
Zlib or BSD terms, as their metadata declares): bitflags, bumpalo,
bytemuck, cfg-if, core-foundation-sys, errno, futures-core, futures-macro,
futures-task, futures-util, libc, log, once_cell, pin-project-lite,
proc-macro2, quote, rustix, serde_core, serde_derive, slab, syn, tokio,
unicode-ident and, for other
targets, js-sys, linux-raw-sys, wasm-bindgen and its macro crates, web-sys,
windows-link and windows-sys.

Since the Windows step the viewer declares `gip-pad` for macOS only
(`[target.'cfg(target_os = "macos")'.dependencies]`): on other systems the
feature `pad` builds without a pad reader and `--play-pad` is refused with
the reason, so no package above is built there. For that step the published
package's manifest was read for which of its dependencies are macOS-only;
nothing of it is copied.

## The viewer on Linux

The GPU viewer opens its window on Linux through winit's X11 and Wayland
backends: Bevy's feature `x11` and `bevy_winit`'s feature `wayland` (the
same `bevy_winit` version Bevy already uses, named directly; Bevy's own
`wayland` feature would also name the clipboard crate's Wayland side, which
Cargo then writes into the lock with its dependency tree although nothing
of it is built). Nothing of these packages is built on macOS or Windows,
and no source of them is copied into this repository. These packages are
new in the viewer's lock (versions as locked; licenses as declared in each
package's own manifest in the registry):

| Package | Version | Declared license |
| --- | --- | --- |
| ab_glyph | 0.2.33 | Apache-2.0 |
| ab_glyph_rasterizer | 0.1.10 | Apache-2.0 |
| ahash | 0.8.17 | MIT OR Apache-2.0 |
| arrayref | 0.3.9 | BSD-2-Clause |
| as-raw-xcb-connection | 1.0.1 | MIT OR Apache-2.0 |
| calloop-wayland-source | 0.3.0 | MIT |
| downcast-rs | 1.2.1 | MIT/Apache-2.0 |
| gethostname | 1.1.0 | Apache-2.0 |
| memmap2 | 0.9.12 | MIT OR Apache-2.0 |
| owned_ttf_parser | 0.25.3 | Apache-2.0 |
| percent-encoding | 2.3.2 | MIT OR Apache-2.0 |
| pkg-config | 0.3.34 | MIT OR Apache-2.0 |
| quick-xml | 0.41.0 | MIT |
| scoped-tls | 1.0.1 | MIT/Apache-2.0 |
| sctk-adwaita | 0.10.1 | MIT |
| smithay-client-toolkit | 0.19.2 | MIT |
| strict-num | 0.1.1 | MIT |
| tiny-skia | 0.11.4 | BSD-3-Clause |
| tiny-skia-path | 0.11.4 | BSD-3-Clause |
| ttf-parser | 0.25.1 | MIT OR Apache-2.0 |
| wayland-backend | 0.3.17 | MIT |
| wayland-client | 0.31.15 | MIT |
| wayland-csd-frame | 0.3.0 | MIT |
| wayland-cursor | 0.31.14 | MIT |
| wayland-protocols | 0.32.13 | MIT |
| wayland-protocols-plasma | 0.3.12 | MIT |
| wayland-protocols-wlr | 0.3.12 | MIT |
| wayland-scanner | 0.31.11 | MIT |
| wayland-sys | 0.31.11 | MIT |
| x11-dl | 2.21.0 | MIT |
| x11rb | 0.13.2 | MIT OR Apache-2.0 |
| x11rb-protocol | 0.13.2 | MIT OR Apache-2.0 |
| xcursor | 0.3.12 | MIT |

Besides the X11 and Wayland client crates themselves: the font and raster
crates (ab_glyph and its rasterizer, owned_ttf_parser, ttf-parser,
tiny-skia and tiny-skia-path, strict-num, arrayref) draw the title bar
winit draws itself under Wayland (`sctk-adwaita`); memmap2 maps the shared
memory a Wayland window draws through; ahash and percent-encoding are
winit's own on Linux, gethostname and as-raw-xcb-connection x11rb's,
scoped-tls the Wayland backend's, and xcursor reads the cursor theme;
quick-xml (used by the macro that turns the Wayland protocol files into
code) and pkg-config (the build scripts of wayland-sys and x11-dl) run at
build time only. downcast-rs 1.2.1 sits beside the 2.x the lock already
had, because the Wayland backend asks for 1.x. No version already
in the lock changed. The Wayland client library is linked from the
system (`libwayland-client`, found through pkg-config: on Debian and
Ubuntu the `libwayland-dev` package); the X11 libraries are opened at
run time.

## Cargo dependencies

Versions and declared licenses from offline locked Cargo metadata. The first-party
crates use MIT OR Apache-2.0. Dependencies are obtained from crates.io; no cloned
third-party code is executed. No new dependency was added for image diagnostics
or reference rendering.

| Package | Version | Declared license |
| --- | --- | --- |
| adler2 | 2.0.1 | 0BSD OR MIT OR Apache-2.0 |
| autocfg | 1.5.1 | Apache-2.0 OR MIT |
| bcn-decode | 0.1.0 | MIT OR Apache-2.0 |
| bitflags | 2.13.2 | MIT OR Apache-2.0 |
| bitstream-io | 4.10.0 | MIT/Apache-2.0 |
| block-buffer | 0.10.4 | MIT OR Apache-2.0 |
| cfg-if | 1.0.5 | MIT OR Apache-2.0 |
| core_detect | 1.0.0 | MIT/Apache-2.0 |
| cpufeatures | 0.2.17 | MIT OR Apache-2.0 |
| crc32fast | 1.5.4 | MIT OR Apache-2.0 |
| crypto-common | 0.1.7 | MIT OR Apache-2.0 |
| deranged | 0.5.9 | MIT OR Apache-2.0 |
| digest | 0.10.7 | MIT OR Apache-2.0 |
| encoding_rs | 0.8.44 | (Apache-2.0 OR MIT) AND BSD-3-Clause |
| enum-map | 2.7.3 | MIT OR Apache-2.0 |
| enum-map-derive | 0.17.0 | MIT OR Apache-2.0 |
| flate2 | 1.1.11 | MIT OR Apache-2.0 |
| generic-array | 0.14.7 | MIT |
| itoa | 1.0.18 | MIT OR Apache-2.0 |
| libc | 0.2.191 | MIT OR Apache-2.0 |
| log | 0.4.35 | MIT OR Apache-2.0 |
| lz4_flex | 0.14.0 | MIT |
| memchr | 2.8.3 | Unlicense OR MIT |
| miniz_oxide | 0.9.1 | MIT OR Zlib OR Apache-2.0 |
| multiversion_no_op | 1.0.0 | Apache-2.0 OR MIT |
| no_std_io2 | 0.9.4 | Apache-2.0 OR MIT |
| num-bigint | 0.4.8 | MIT OR Apache-2.0 |
| num-conv | 0.2.2 | MIT OR Apache-2.0 |
| num-derive | 0.4.2 | MIT OR Apache-2.0 |
| num-integer | 0.1.47 | MIT OR Apache-2.0 |
| num-traits | 0.2.19 | MIT OR Apache-2.0 |
| powerfmt | 0.2.1 | MIT OR Apache-2.0 |
| proc-macro2 | 1.0.107 | MIT OR Apache-2.0 |
| quote | 1.0.47 | MIT OR Apache-2.0 |
| rustversion | 1.0.23 | MIT OR Apache-2.0 |
| scopeguard | 1.2.0 | MIT OR Apache-2.0 |
| serde | 1.0.229 | MIT OR Apache-2.0 |
| serde_core | 1.0.229 | MIT OR Apache-2.0 |
| serde_derive | 1.0.229 | MIT OR Apache-2.0 |
| serde_json | 1.0.154 | MIT OR Apache-2.0 |
| sha2 | 0.10.9 | MIT OR Apache-2.0 |
| simd-adler32 | 0.3.10 | MIT |
| simdutf8 | 0.1.5 | MIT OR Apache-2.0 |
| simple_asn1 | 0.6.4 | ISC |
| swf | 0.4.0 | MIT OR Apache-2.0 |
| syn | 2.0.119 | MIT OR Apache-2.0 |
| syn | 3.0.9 | MIT OR Apache-2.0 |
| thiserror | 2.0.21 | MIT OR Apache-2.0 |
| thiserror-impl | 2.0.21 | MIT OR Apache-2.0 |
| time | 0.3.55 | MIT OR Apache-2.0 |
| time-core | 0.1.9 | MIT OR Apache-2.0 |
| time-macros | 0.2.32 | MIT OR Apache-2.0 |
| twox-hash | 2.1.5 | MIT |
| typenum | 1.20.1 | MIT OR Apache-2.0 |
| unicode-ident | 1.0.27 | (MIT OR Apache-2.0) AND Unicode-3.0 |
| version_check | 0.9.5 | MIT/Apache-2.0 |
| zmij | 1.0.23 | MIT |

`bcn-decode` supplies BC6H/BC7 decoding; the other texture layouts and DDS framing
are local. `flate2` uses its Rust backend, and `lz4_flex` handles bounded LZ4
blocks/frames. `serde`/`serde_json` serialize explicit reports; `sha2` and
`twox-hash` implement content/checksum hashing. Transitive codec, hash and macro
packages are listed above. Neither the `ba2` crate nor DirectXTex is used.
