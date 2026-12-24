---
name: geoquiz
---
Tasks for geoquiz. Add one with: clask add "Title"
Format: https://github.com/Thenlie/clask#format

---
id: scaffold-rust-project
title: Scaffold Rust project
priority: 1
status: done
tags: [setup]
created: 2026-12-23
completed: 2026-12-23
effort: s
---
cargo init; ratatui + crossterm for text UI; kitty graphics written directly (kitty-only, no fallback renderer).

---
id: build-country-data-pipeline
title: Build country data pipeline
priority: 1
status: done
tags: [data]
created: 2026-12-23
completed: 2026-12-23
effort: m
---
Natural Earth 50m admin-0 (public domain), simplified and embedded in binary; fully offline at runtime. Key on ADM0_A3 (ISO_A3 is -99 for France/Norway). Map features to quiz list; territories (Greenland, Puerto Rico, Western Sahara, etc.) fill with owner. Each country tagged with region.

---
id: country-list-197-default-with-196-option
title: Country list 197 default with 196 option
priority: 2
status: done
tags: [data]
created: 2026-12-23
completed: 2026-12-23
effort: s
---
197 = 193 UN + Vatican, Palestine, Kosovo, Taiwan. 196 drops Palestine. Configurable.

---
id: alias-table-and-answer-matching
title: Alias table and answer matching
priority: 1
status: done
tags: [game]
created: 2026-12-23
completed: 2026-12-23
effort: m
---
Auto-accept as soon as typed text matches (no Enter). Normalize by ignoring spaces and capitalization ('southkorea' valid). Otherwise exact spelling required; no typo forgiveness. Accepted aliases (USA, UK, DRC, Ivory Coast, Burma, Czechia, ...) come from alias table. Decide during build: diacritic folding and punctuation (hyphens/apostrophes) handling.

---
id: projection-and-polygon-rasterizer
title: Projection and polygon rasterizer
priority: 1
status: done
tags: [map]
created: 2026-12-23
completed: 2026-12-23
effort: m
---
Project lon/lat, drop Antarctica, scanline-fill polygons into country-index buffer per viewport. Draw borders for unguessed countries (borders always visible). Colors: unguessed, guessed, missed (red).

---
id: kitty-graphics-output
title: Kitty graphics output
priority: 1
status: in-progress
tags: [map]
created: 2026-12-23
effort: m
---
Transmit frames via kitty graphics protocol; compressed (o=z) or temp file (t=t) so pan/zoom stays smooth. Handle terminal resize.

---
id: tiny-country-markers
title: Tiny country markers
priority: 2
status: done
tags: [map]
created: 2026-12-23
completed: 2026-12-23
effort: s
---
Circle markers for sub-pixel countries (Vatican, Nauru, Tuvalu, ...) at world view; fade out once zoom shows real shape.

---
id: zoom-and-pan-controls
title: Zoom and pan controls
priority: 2
status: done
tags: [map]
created: 2026-12-23
completed: 2026-12-23
effort: m
---
Keyboard only: arrow keys pan, +/- zoom. Map never moves on its own (no auto-pan to guessed country). Keys must not clash with answer typing.

---
id: region-viewports-on-number-keys
title: Region viewports on number keys
priority: 2
status: done
tags: [map]
created: 2026-12-23
completed: 2026-12-23
effort: s
---
Number keys jump to saved region viewports (world, Europe, Africa, Asia, Americas, Oceania, Caribbean...).

---
id: core-game-loop
title: Core game loop
priority: 1
status: done
tags: [game]
created: 2026-12-23
completed: 2026-12-23
effort: m
---
Input box, score (n/total), auto-accept clears input, win detection, give up.

---
id: configurable-timer-modes
title: Configurable timer modes
priority: 2
status: done
tags: [game]
created: 2026-12-23
completed: 2026-12-23
effort: s
---
Two modes: countdown (game ends when timer hits zero) and count-up (no limit, reports time taken). Configurable duration for countdown.

---
id: end-of-game-reveal
title: End of game reveal
priority: 2
status: done
tags: [game]
created: 2026-12-23
completed: 2026-12-23
effort: s
---
On give-up or timeout, missed countries shown in red on map; missed also visible in list view.

---
id: toggleable-country-list-view
title: Toggleable country list view
priority: 2
status: done
tags: [ui]
created: 2026-12-23
completed: 2026-12-23
effort: m
---
Key toggles between map view and list view (map is default). List shows named countries grouped by region, alphabetical within region, with per-region counts.

---
id: persist-stats
title: Persist stats
priority: 3
status: done
tags: [stats]
created: 2026-12-23
completed: 2026-12-23
effort: m
---
Save best times, game history, most-often-missed countries. No resume of unfinished games.

---
id: config-file-and-cli-flags
title: Config file (CLI flags done)
priority: 3
status: todo
tags: [setup]
created: 2026-12-23
effort: s
---
Timer mode/duration, 196 vs 197 list.

---
id: per-continent-quiz-modes
title: Per-continent quiz modes
priority: 4
status: done
tags: [game]
created: 2026-12-23
completed: 2026-12-23
effort: m
---
Later: quiz limited to one continent. Capitals/flags modes out of scope.

---
id: evaluate-10m-data-for-deep-zoom
title: Evaluate 10m data for deep zoom
priority: 4
status: todo
tags: [data]
created: 2026-12-23
effort: s
---
Decide after seeing 50m data zoomed in on small islands.

---
id: verify-map-display-in-ghostty-or-kitty
title: Verify map display in Ghostty or kitty
priority: 1
status: todo
tags: [map]
created: 2026-12-23
effort: s
---
Kitty graphics output only checked through escape-sequence log and PNG snapshots, never seen in a real kitty-protocol terminal. Check: image placement, flicker on pan/zoom, retina sharpness, list toggle clears image, resize.

---
id: list-view-shows-blank-slots-for
title: List view shows blank slots for unguessed countries
priority: 2
status: done
tags: [ui]
created: 2026-12-23
completed: 2026-12-23
effort: s
---

---
id: show-region-key-legend
title: Show region key legend
priority: 2
status: done
tags: [ui]
created: 2026-12-23
completed: 2026-12-23
effort: s
---
Help area lists each key with its region, e.g. '5 - North America', instead of '1-9 regions'.

---
id: map-wraps-around-the-date-line
title: Map wraps around the date line
priority: 2
status: done
tags: [map]
created: 2026-12-23
completed: 2026-12-23
effort: s
---
Panning wraps horizontally so Oceania can show Samoa, Tonga and Kiribati next to Fiji.

---
id: disable-region-number-keys-in-region
title: Disable region number keys in region quiz
priority: 2
status: done
tags: [ui]
created: 2026-12-24
completed: 2026-12-24
effort: s
---
With --region, hide the region key legend and make number keys do nothing. Pan and zoom still work.

---
id: show-country-name-on-mouse-hover
title: Show country name on mouse hover
priority: 2
status: done
tags: [ui]
created: 2026-12-24
completed: 2026-12-24
effort: m
---
Hovering a guessed country shows its name. After the game ends, hovering a missed (red) country shows its name too. Unguessed countries show nothing while the game is active.

---
id: verify-mouse-hover-in-ghostty-or-kitty
title: Verify mouse hover in Ghostty or kitty
priority: 1
status: todo
tags: [ui]
created: 2026-12-24
effort: s
---
Hover checked only with unit tests and scripted cell-precision mouse events. Pixel-precise mode (SGR 1016) and its detection have not run in a real terminal. Check: name follows the mouse, tiny markers respond, no stray characters appear in the answer box at startup.
