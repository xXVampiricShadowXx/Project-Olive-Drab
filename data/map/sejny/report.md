# Sejny map: build report

Built by `olive-drab-mapgen` from OpenStreetMap data as of 2026-12-01T00:00:00Z (the Overpass database reported 2026-12-03T18:07:06Z). Map data from OpenStreetMap, (c) OpenStreetMap contributors, available under the Open Database License 1.0: https://www.openstreetmap.org/copyright. This file is derived from OpenStreetMap data, so it is under the Open Database License 1.0 (ODbL) as well: https://opendatacommons.org/licenses/odbl/1-0/. LICENSING.md explains.

Every result below is a **placeholder** from formulas M1 to M6 in `crates/README.md`, unless it says the rule owner chose it. Nothing here is decided.

## Grid

- 8 columns by 8 rows of 500 m sectors: 4.0 by 4.0 km.
- UTM zone 34N, the grid MGRS uses. West edge at easting 651500, north edge at northing 6000000.
- North-west corner 54.12578 N, 23.31842 E; south-east corner 54.08866 N, 23.37752 E.

## Map

| | A | B | C | D | E | F | G | H |
|---|---|---|---|---|---|---|---|---|
| **1** | Złota Wieś<br>open | Sejny<br>broken | Adama Mickiewicza<br>open | Cyganowo<br>woods | Woods E1<br>woods | Woods F1<br>woods | Woods G1<br>woods | Woods H1<br>woods |
| **2** | Kolonia Sejny<br>road | Rough ground B2<br>broken | Gorzelnia<br>broken | Adama Mickiewicza<br>road | Woods E2<br>woods | Woods F2<br>woods | Woods G2<br>woods | Fields H2<br>open |
| **3** | Fields A3<br>open | Elektryczna<br>road | Łąkowa<br>built | Adama Mickiewicza<br>road | Wileńska<br>built | Fields F3<br>open | Kolonia<br>open | Fields H3<br>open |
| **4** | Radziuszki<br>road | Elektryczna<br>road | Stanisława Konarskiego<br>built | Konarskiego<br>built | Bartosza Głowackiego<br>built | Bartosza Głowackiego<br>open | Fields G4<br>open | Fields H4<br>open |
| **5** | Fields A5<br>open | Fields B5<br>open | Pogodna<br>open | Wojska Polskiego<br>built | Strażacka<br>built | Powstańców Sejneńskich<br>built | Powstańców Sejneńskich<br>road | Road H5<br>road |
| **6** | Fields A6<br>open | Fields B6<br>open | Wacława Zawadzkiego<br>road | Wojska Polskiego<br>road | 1 Maja<br>road | Młynarska<br>open | Fields G6<br>open | Fields H6<br>open |
| **7** | Fields A7<br>open | Marynowo-Kolonia<br>road | Fields C7<br>open | Fields D7<br>open | 1 Maja<br>open | Posejny<br>open | Fields G7<br>open | Fields H7<br>open |
| **8** | Road A8<br>road | Fields B8<br>open | Fields C8<br>open | Road D8<br>road | Fields E8<br>open | Fields F8<br>open | Fields G8<br>open | Fields H8<br>open |

## Sectors

Shares are of the sector's land; water is of the whole sector. "Labels" lists every terrain whose M1 threshold the sector passed, most restrictive first.

| Sector | Name | Name from | Terrain | Labels | Built | Buildings | Woods | Broken | Open | Water | Main road | MGRS, south-west corner |
|---|---|---|---|---|---|---|---|---|---|---|---|---|
| A1 | Złota Wieś | place (node 3009669704) | open | none | 0% | 0% | 13% | 0% | 86% | 2% | 88 m | 34U FE 515 995 |
| B1 | Sejny | landmark (relation 3642817) | broken | broken | 1% | 1% | 29% | 24% | 46% | 56% | 0 m | 34U FE 520 995 |
| C1 | Adama Mickiewicza | longest street, 112 m (way 180680390) | open | none | 9% | 2% | 0% | 19% | 71% | 56% | 258 m | 34U FE 525 995 |
| D1 | Cyganowo | place (node 3009662349) | woods | woods, broken | 29% | 2% | 55% | 0% | 16% | 0% | 275 m | 34U FE 530 995 |
| E1 | Woods E1 | no named feature: terrain | woods | woods, broken | 0% | 0% | 88% | 0% | 12% | 0% | 0 m | 34U FE 535 995 |
| F1 | Woods F1 | no named feature: terrain | woods | woods, broken, road | 0% | 0% | 98% | 0% | 2% | 0% | 653 m | 34U FE 540 995 |
| G1 | Woods G1 | no named feature: terrain | woods | woods, broken | 0% | 0% | 100% | 0% | 0% | 0% | 0 m | 34U FE 545 995 |
| H1 | Woods H1 | no named feature: terrain | woods | woods, broken | 0% | 0% | 96% | 0% | 4% | 0% | 0 m | 34U FE 550 995 |
| A2 | Kolonia Sejny | place (node 3009664071) | road | road | 0% | 0% | 6% | 0% | 94% | 0% | 555 m | 34U FE 515 990 |
| B2 | Rough ground B2 | no named feature: terrain | broken | broken | 2% | 2% | 1% | 64% | 33% | 59% | 0 m | 34U FE 520 990 |
| C2 | Gorzelnia | place (node 3009663163) | broken | broken | 3% | 1% | 0% | 63% | 34% | 16% | 0 m | 34U FE 525 990 |
| D2 | Adama Mickiewicza | longest street, 649 m (way 180680390) | road | road | 15% | 2% | 30% | 1% | 54% | 0% | 817 m | 34U FE 530 990 |
| E2 | Woods E2 | no named feature: terrain | woods | woods, broken | 0% | 0% | 97% | 0% | 3% | 0% | 90 m | 34U FE 535 990 |
| F2 | Woods F2 | no named feature: terrain | woods | woods, broken, road | 0% | 0% | 94% | 3% | 2% | 0% | 466 m | 34U FE 540 990 |
| G2 | Woods G2 | no named feature: terrain | woods | woods, broken | 0% | 0% | 70% | 0% | 30% | 0% | 0 m | 34U FE 545 990 |
| H2 | Fields H2 | no named feature: terrain | open | none | 4% | 0% | 40% | 0% | 57% | 0% | 0 m | 34U FE 550 990 |
| A3 | Fields A3 | no named feature: terrain | open | none | 0% | 0% | 6% | 0% | 94% | 0% | 320 m | 34U FE 515 985 |
| B3 | Elektryczna | longest street, 120 m (way 309782981) | road | road | 1% | 1% | 2% | 0% | 97% | 4% | 538 m | 34U FE 520 985 |
| C3 | Łąkowa | longest street, 361 m (way 180680400) | built | built | 51% | 7% | 2% | 7% | 40% | 32% | 361 m | 34U FE 525 985 |
| D3 | Adama Mickiewicza | longest street, 390 m (way 68884192) | road | road | 33% | 4% | 5% | 29% | 32% | 13% | 644 m | 34U FE 530 985 |
| E3 | Wileńska | longest street, 394 m (way 234250934) | built | built, road | 56% | 9% | 16% | 1% | 27% | 0% | 1067 m | 34U FE 535 985 |
| F3 | Fields F3 | no named feature: terrain | open | none | 21% | 2% | 11% | 10% | 58% | 0% | 0 m | 34U FE 540 985 |
| G3 | Kolonia | place (node 3009664168) | open | none | 10% | 1% | 0% | 0% | 90% | 0% | 0 m | 34U FE 545 985 |
| H3 | Fields H3 | no named feature: terrain | open | none | 5% | 1% | 0% | 0% | 95% | 0% | 0 m | 34U FE 550 985 |
| A4 | Radziuszki | place (node 31520943) | road | road | 4% | 1% | 1% | 0% | 95% | 0% | 501 m | 34U FE 515 980 |
| B4 | Elektryczna | longest street, 150 m (way 309782981) | road | road | 1% | 1% | 0% | 19% | 81% | 0% | 651 m | 34U FE 520 980 |
| C4 | Stanisława Konarskiego | longest street, 688 m (way 309782982) | built | built, road | 74% | 7% | 0% | 0% | 26% | 0% | 1484 m | 34U FE 525 980 |
| D4 | Konarskiego | longest street, 323 m (way 254161697) | built | built, road | 100% | 7% | 0% | 0% | 0% | 0% | 1511 m | 34U FE 530 980 |
| E4 | Bartosza Głowackiego | longest street, 506 m (way 173998397) | built | built, road | 90% | 9% | 1% | 4% | 5% | 0% | 480 m | 34U FE 535 980 |
| F4 | Bartosza Głowackiego | longest street, 932 m (way 180680403) | open | none | 33% | 2% | 1% | 10% | 56% | 1% | 0 m | 34U FE 540 980 |
| G4 | Fields G4 | no named feature: terrain | open | none | 3% | 1% | 4% | 0% | 94% | 0% | 0 m | 34U FE 545 980 |
| H4 | Fields H4 | no named feature: terrain | open | none | 0% | 0% | 0% | 0% | 100% | 0% | 0 m | 34U FE 550 980 |
| A5 | Fields A5 | no named feature: terrain | open | none | 1% | 0% | 2% | 0% | 98% | 0% | 0 m | 34U FE 515 975 |
| B5 | Fields B5 | no named feature: terrain | open | none | 3% | 0% | 1% | 0% | 96% | 0% | 0 m | 34U FE 520 975 |
| C5 | Pogodna | longest street, 350 m (way 902590120) | open | none | 32% | 5% | 1% | 0% | 66% | 0% | 0 m | 34U FE 525 975 |
| D5 | Wojska Polskiego | longest street, 652 m (way 173999447) | built | built, road | 92% | 14% | 0% | 0% | 8% | 0% | 1481 m | 34U FE 530 975 |
| E5 | Strażacka | longest street, 457 m (way 173998413) | built | built, road | 99% | 13% | 0% | 1% | 0% | 0% | 1155 m | 34U FE 535 975 |
| F5 | Powstańców Sejneńskich | longest street, 509 m (way 180680405) | built | built, road | 64% | 6% | 9% | 0% | 27% | 2% | 509 m | 34U FE 540 975 |
| G5 | Powstańców Sejneńskich | longest street, 230 m (way 180680405) | road | road | 2% | 0% | 4% | 0% | 95% | 4% | 506 m | 34U FE 545 975 |
| H5 | Road H5 | no named feature: terrain | road | road | 1% | 1% | 3% | 0% | 96% | 0% | 512 m | 34U FE 550 975 |
| A6 | Fields A6 | no named feature: terrain | open | none | 1% | 0% | 3% | 0% | 97% | 0% | 0 m | 34U FE 515 970 |
| B6 | Fields B6 | no named feature: terrain | open | none | 7% | 0% | 1% | 0% | 92% | 0% | 109 m | 34U FE 520 970 |
| C6 | Wacława Zawadzkiego | longest street, 499 m (way 986793963) | road | road | 8% | 1% | 0% | 0% | 92% | 0% | 608 m | 34U FE 525 970 |
| D6 | Wojska Polskiego | longest street, 560 m (way 178771965) | road | road | 38% | 4% | 0% | 0% | 62% | 0% | 906 m | 34U FE 530 970 |
| E6 | 1 Maja | longest street, 514 m (way 173998831) | road | road | 39% | 5% | 22% | 5% | 33% | 1% | 640 m | 34U FE 535 970 |
| F6 | Młynarska | longest street, 453 m (way 178797853) | open | none | 17% | 1% | 2% | 0% | 81% | 0% | 0 m | 34U FE 540 970 |
| G6 | Fields G6 | no named feature: terrain | open | none | 3% | 0% | 2% | 0% | 95% | 1% | 0 m | 34U FE 545 970 |
| H6 | Fields H6 | no named feature: terrain | open | none | 9% | 2% | 1% | 0% | 91% | 0% | 0 m | 34U FE 550 970 |
| A7 | Fields A7 | no named feature: terrain | open | none | 5% | 1% | 7% | 0% | 89% | 0% | 143 m | 34U FE 515 965 |
| B7 | Marynowo-Kolonia | place (node 3009665054) | road | road | 10% | 1% | 0% | 0% | 90% | 0% | 582 m | 34U FE 520 965 |
| C7 | Fields C7 | no named feature: terrain | open | none | 1% | 0% | 0% | 0% | 99% | 2% | 0 m | 34U FE 525 965 |
| D7 | Fields D7 | no named feature: terrain | open | none | 17% | 1% | 5% | 0% | 78% | 0% | 255 m | 34U FE 530 965 |
| E7 | 1 Maja | longest street, 223 m (way 921063614) | open | none | 24% | 3% | 7% | 0% | 69% | 0% | 256 m | 34U FE 535 965 |
| F7 | Posejny | place (node 31521213) | open | none | 0% | 0% | 4% | 0% | 96% | 0% | 0 m | 34U FE 540 965 |
| G7 | Fields G7 | no named feature: terrain | open | none | 0% | 0% | 0% | 0% | 100% | 0% | 0 m | 34U FE 545 965 |
| H7 | Fields H7 | no named feature: terrain | open | none | 0% | 0% | 2% | 0% | 97% | 0% | 0 m | 34U FE 550 965 |
| A8 | Road A8 | no named feature: terrain | road | road | 6% | 1% | 0% | 0% | 94% | 0% | 531 m | 34U FE 515 960 |
| B8 | Fields B8 | no named feature: terrain | open | none | 2% | 0% | 0% | 0% | 98% | 0% | 0 m | 34U FE 520 960 |
| C8 | Fields C8 | no named feature: terrain | open | none | 7% | 1% | 0% | 0% | 93% | 1% | 0 m | 34U FE 525 960 |
| D8 | Road D8 | no named feature: terrain | road | road | 8% | 0% | 0% | 0% | 91% | 0% | 501 m | 34U FE 530 960 |
| E8 | Fields E8 | no named feature: terrain | open | none | 10% | 0% | 22% | 0% | 68% | 0% | 0 m | 34U FE 535 960 |
| F8 | Fields F8 | no named feature: terrain | open | none | 1% | 1% | 8% | 0% | 91% | 0% | 0 m | 34U FE 540 960 |
| G8 | Fields G8 | no named feature: terrain | open | none | 1% | 1% | 2% | 0% | 97% | 0% | 0 m | 34U FE 545 960 |
| H8 | Fields H8 | no named feature: terrain | open | none | 0% | 0% | 2% | 0% | 98% | 0% | 0 m | 34U FE 550 960 |

## River and crossings

- River: Marycha, 1 line parts. River edges (PLACEHOLDER from formula M2): B1-C1, B1-B2, A2-B2, B2-B3, C2-C3, D2-D3, D3-E3, D4-E4, E4-E5, E5-F5, E6-F6, E7-F7, E8-F8.
- Crossings (PLACEHOLDER from formula M3): D2-D3, D4-E4, E4-E5, E5-F5.
  - D2-D3: bridge on Łąkowa (tertiary, way 195180279)
  - D4-E4: bridge on Wileńska (tertiary, way 260514517)
  - D4-E4: bridge on an unnamed way (footway, way 1295811986)
  - D4-E4: bridge on an unnamed way (footway, way 911333808)
  - E4-E5: bridge on an unnamed way (footway, way 260758245)
  - E5-F5: bridge on Powstańców Sejneńskich (secondary, way 260603924)
  - E5-F5: bridge on an unnamed way (footway, way 1295811991)
  - E5-F5: bridge on an unnamed way (footway, way 1295811995)

## Approaches

- Tertiary road (N) (PLACEHOLDER from formula M5): north edge, entry sectors C1, F1.
- Road 653 (E) (PLACEHOLDER from formula M5): east edge, entry sectors H5.
- Road 663 (S) (PLACEHOLDER from formula M5): south edge, entry sectors D8.
- Road 651 (W) (PLACEHOLDER from formula M5): west edge, entry sectors A1, A4, A8.

## Control pairs and objectives

- Town centre (PLACEHOLDER from formula M6): D5 and E5.
- Town hall (PLACEHOLDER from formula M6): C4 and D4.
- Objective Town centre: central control, D5 and E5.
- Objective Town hall: civic control, C4 and D4.

## For the rule owner to check

- B1 is 56% water. The rules have no water terrain, so it is broken from its land; units can walk into it.
- C1 is 56% water. The rules have no water terrain, so it is open from its land; units can walk into it.
- B2 is 59% water. The rules have no water terrain, so it is broken from its land; units can walk into it.
