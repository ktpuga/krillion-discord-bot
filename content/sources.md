# Launch-pack editorial notes

Reviewed 2026-12-16. All prompts and layouts are original. These links document factual category boundaries; answer ranking is an editorial estimate, not a claim from these sources. No prose or artwork is copied from the references.

| Prompt family | Reference and review boundary |
| --- | --- |
| Planets, terrestrial/giant planets, long planet names | [NASA planets](https://science.nasa.gov/solar-system/planets/): eight planets; Pluto excluded. English-name length derived from this set. |
| Five recognized dwarf planets | [NASA solar-system facts](https://science.nasa.gov/solar-system/solar-system-facts/): Ceres, Pluto, Eris, Haumea, Makemake; candidate bodies excluded. |
| Galilean moons | [NASA Jupiter moons](https://science.nasa.gov/jupiter/jupiter-moons/): Io, Europa, Ganymede, Callisto. |
| Apollo moonwalkers | [NASA Moonwalkers](https://science.nasa.gov/moon/moon-walkers/): 12 Apollo moonwalkers; lunar orbiters excluded. Common first-name variants and surnames accepted. |
| Elements and groups | [Royal Society of Chemistry periodic table](https://periodic-table.rsc.org/): use atomic-number ranges and explicit group boundaries. Group 1 question excludes hydrogen; group 17 and 18 questions exclude atomic numbers >=100. Single-letter symbols checked across all elements. American/British aluminium and sulfur variants included. |
| Greek alphabet | [Cambridge Greek alphabet](https://assets.cambridge.org/97805211/98608/excerpt/9780521198608_excerpt.pdf): partition the standard 24 letters into three groups of eight; archaic letters excluded. Greek glyph aliases accepted. |
| NATO alphabet | [NATO alphabet](https://www.nato.int/en/about-us/nato-history/history-by-theme/symbols-of-nato/nato-phonetic-alphabet): A–G, H–N, O–U partitions. Official Alfa and Juliett variants included. |
| Canadian provinces | [Government of Canada](https://www.canada.ca/en/immigration-refugees-citizenship/services/settle-canada/provinces-territories.html): ten provinces, not the three territories. |
| Australian states | [Tourism Australia](https://www.australia.com/en/facts-and-planning/about-australia/cities-states-and-territories.html): six states, not territories. |
| Chess pieces and promotion | [FIDE laws, articles 2 and 3](https://www.fide.com/FIDE/handbook/LawsOfChess.pdf): six piece types including pawn; promotion to queen, rook, bishop, or knight. These basic rules are stable; this is not a tournament-rules implementation. |
| New England | [US Census divisional grouping](https://www2.census.gov/ces/wp/2020/CES-WP-20-42R.pdf): six states; postal abbreviations accepted. |

## Directly enumerable conventional categories

The following use elementary definitions and were checked by enumerating their complete finite sets rather than estimating examples:

- Gregorian months: 31-day and 30-day sets; January–June and July–December partitions. February never belongs to the 30/31-day sets.
- Seven weekdays, four temperate seasons, five conventional English vowel letters excluding Y, and the seven ROYGBIV colour names. These are explicitly named conventions rather than universal natural classifications.
- French-suited cards: four suits and thirteen ranks, excluding jokers. Standard die: integers 1 through 6.
- Mathematical sets: primes below 20 and between 20 and 50; positive squares <=100; positive cubes <=1000. Tests independently generate these sets.
- Platonic solids: the five convex regular polyhedra. Cube/hexahedron are one answer. Polygon prompt requests general side-count names, not specific subtypes such as square.
- Roman numerals: I, V, X, L, C, D, M only. Tetrominoes use the seven standard one-sided letter labels, distinguishing reflected J/L and S/Z.
- Conventional Western tropical zodiac: twelve signs; Ophiuchus excluded by the explicit convention.
- Geography: seven-continent model with Australia (not the broader Oceania region); four UK constituent countries; twelve sovereign South American countries; five North American Great Lakes. Use names, not adjectival demonyms.

## Review limits

The launch pack is intentionally approachable and several days revisit a broad subject with different constraints. Finite sets make scoring deterministic, but they do not establish realistic rarity. Small categories such as suits and vowels have especially subjective difficulty differences. Server playtesting should tune those ratings **before** publication. New content requires the same factual and alias review; schema validation alone is not editorial approval.
