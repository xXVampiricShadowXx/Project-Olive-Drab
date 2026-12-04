# Sejny: terrain map report

The map builder wrote this report with the terrain package in this folder. It holds OpenStreetMap data, so it is under the Open Database License 1.0 (ODbL), as LICENSING.md explains: © OpenStreetMap contributors, Open Database License 1.0: https://www.openstreetmap.org/copyright. It also holds data from Główny Urząd Geodezji i Kartografii (GUGiK), www.geoportal.gov.pl: free of charge and free to use for any purpose.

The map is a square of 10 by 10 km on UTM zone 34, from 34U FE 48 93 in the south-west corner to 34U FF 58 03 in the north-east, in 2,000 by 2,000 cells of 5 m. Built by olive-drab-mapgen 0.1.0.

## Sources

| Source | Used for | Date | Terms |
|---|---|---|---|
| [BDOT10k](https://opendata.geoportal.gov.pl/bdot10k/schemat2021/SHP/20/2009_SHP.zip) | land cover (cover.png), buildings, roads and paths, water, bridges, barriers, power lines, landmarks and places | 2026-03-19 | Główny Urząd Geodezji i Kartografii (GUGiK), www.geoportal.gov.pl: free of charge and free to use for any purpose |
| [NMT, the terrain model](https://mapy.geoportal.gov.pl/wss/service/PZGIK/NMT/GRID1/WCS/DigitalTerrainModel) | the height of the ground (ground.png), from 5 m cell averages | downloaded 2026-12-04 | Główny Urząd Geodezji i Kartografii (GUGiK), www.geoportal.gov.pl: free of charge and free to use for any purpose |
| [NMPT, the surface model](https://mapy.geoportal.gov.pl/wss/service/PZGIK/NMPT/GRID1/WCS/DigitalSurfaceModel) | the height of trees and buildings (surface.png) and buildings' heights, from 5 m cell averages | downloaded 2026-12-04 | Główny Urząd Geodezji i Kartografii (GUGiK), www.geoportal.gov.pl: free of charge and free to use for any purpose |
| [OpenStreetMap](https://www.openstreetmap.org) | objectives and protected sites, and footbridges and fords BDOT10k leaves out | 2026-12-01 | © OpenStreetMap contributors, Open Database License 1.0: https://www.openstreetmap.org/copyright |

## The ground

The ground lies from 123.5 m above sea level, at 34U FE 5476 9305, to 166.3 m, at 34U FE 5771 9728, and 137.9 m on average (EVRF2007 heights).

| Land cover | Square km | Share |
|---|---:|---:|
| open | 72.01 | 72.0% |
| orchard | 0.61 | 0.6% |
| scrub | 0.44 | 0.4% |
| woods | 18.99 | 19.0% |
| built-up | 2.93 | 2.9% |
| paved | 0.72 | 0.7% |
| building | 0.62 | 0.6% |
| river | 0.11 | 0.1% |
| lake | 3.53 | 3.5% |
| pit | 0.04 | 0.0% |

Wet ground (marsh, bog and reeds) covers 6.60 square km under the cover above. Something at least 2 m tall, trees or buildings, stands on 27.4% of the map.

## Features

**Buildings:** 4,455, of which 4,186 have their height from the surface model and the rest from their floors (placeholder T1).

| Use | Buildings |
|---|---:|
| commercial | 75 |
| education | 28 |
| farm | 2,246 |
| health | 11 |
| industrial | 34 |
| office | 29 |
| other | 26 |
| residential | 1,705 |
| storage | 29 |
| transport | 272 |

The tallest buildings:

- 32.9 m, other at 34U FE 5333 9817, Sanktuarium Matki Bożej Sejeńskiej
- 24.5 m, farm at 34U FE 4897 9889
- 22.7 m, farm at 34U FF 5345 0273
- 22.5 m, farm at 34U FF 5054 0100
- 21.5 m, farm at 34U FE 5405 9863

| Lines | Kind | Pieces | Km |
|---|---|---:|---:|
| Barriers | cutting | 105 | 5.3 |
| Barriers | embankment | 191 | 12.1 |
| Barriers | escarpment | 421 | 16.9 |
| Barriers | hedge | 93 | 9.8 |
| Barriers | levee | 20 | 2.5 |
| Barriers | tree row | 544 | 52.0 |
| Barriers | wall | 62 | 1.8 |
| Power lines | high voltage | 1 | 5.0 |
| Power lines | medium voltage | 216 | 103.4 |
| Rivers, streams and ditches | ditch | 1,639 | 246.4 |
| Rivers, streams and ditches | ditch (underground) | 2 | 0.2 |
| Rivers, streams and ditches | river | 6 | 16.7 |
| Rivers, streams and ditches | stream | 17 | 41.6 |
| Roads and paths | access | 10 | 2.2 |
| Roads and paths | alley | 98 | 6.5 |
| Roads and paths | collector | 244 | 36.9 |
| Roads and paths | cycleway | 39 | 8.1 |
| Roads and paths | internal | 901 | 167.6 |
| Roads and paths | local | 515 | 107.3 |
| Roads and paths | main | 100 | 10.3 |
| Roads and paths | path | 38 | 4.4 |
| Roads and paths | ride | 77 | 17.8 |
| Roads and paths | trunk | 37 | 6.8 |

9 pieces of road and path run on bridges.

| Crossings | From | Count |
|---|---|---:|
| bridge | BDOT10k | 8 |
| footbridge | BDOT10k | 1 |
| footbridge | OpenStreetMap | 1 |
| ford | OpenStreetMap | 2 |

| Landmarks | Count |
|---|---:|
| chimney | 9 |
| fountain | 2 |
| mast | 6 |
| monument | 4 |
| pylon | 19 |
| shrine | 85 |
| tower | 1 |
| well | 13 |

**Places:** 54.

- colony: Kolonia, Marynowo-Kolonia
- settlement: Klejwy
- town: Sejny
- town part: Cyganowo, Gorzelnia
- village: Babańce, Bosse, Daniłowce, Degucie, Gawiniańce, Grudziewszczyzna, Gryszkańce, Iwanówka, Kolonia Sejny, Konstantynówka, Lasanka, Marynowo, Michnowce, Olszanka, Pomorze, Posejanka, Posejny, Poćkuny, Radziuszki, Skustele, Stabieńszczyzna, Sumowo, Sztabinki, Zaleskie, Zaruby, Łopuchowo, Łumbie, Świackie, Żegary
- village part: Bierżynie, Budziewizna (2), Cyganowo, Lasanka-Morgi, Lasanka-Orzechowo, Maciejowizna, Marcinkańce, Nikolsk, Olszanka, Orzechowo, Osada-Łumbie, Podgawiniańce, Pomorzanka, Wakanty, Zagówiec, Zielonka, Złota Wieś, Łejmelowizna

**Named water:**

- Gaładuś, lake, 60 ha on the map, labelled at 34U FF 5772 0240
- Dmitrowo, lake, 59 ha on the map, labelled at 34U FE 4899 9584
- Sejny, lake, 33 ha on the map, labelled at 34U FE 5241 9986
- Jezioro Płaskie, lake, 29 ha on the map, labelled at 34U FF 4874 0203
- Sztabinki, lake, 24 ha on the map, labelled at 34U FF 5786 0002
- Jezioro Białe Sejneńskie, lake, 21 ha on the map, labelled at 34U FE 4926 9993
- Jezioro Pyre, lake, 16 ha on the map, labelled at 34U FE 5781 9883
- Sumowo, lake, 13 ha on the map, labelled at 34U FE 4951 9561
- Marycha, river, 10 ha on the map, labelled at 34U FE 5373 9617
- Iłgiel, lake, 8.1 ha on the map, labelled at 34U FE 4944 9752
- Białowierśnie, lake, 7.5 ha on the map, labelled at 34U FE 5061 9313
- Rajście, lake, 6.5 ha on the map, labelled at 34U FF 5666 0093
- Druć, lake, 4.5 ha on the map, labelled at 34U FF 5596 0268
- Jezioro Gawiniańskie, lake, 4.2 ha on the map, labelled at 34U FF 5453 0068
- Budziewizna, lake, 3.1 ha on the map, labelled at 34U FE 5525 9406
- Samanis, lake, 0.6 ha on the map, labelled at 34U FE 5798 9816
- Klejwy, lake, 0.1 ha on the map, labelled at 34U FF 4873 0299

## Objectives and protected sites

These are the sites in `sites.toml`, which the builder left as it was. The numbers match the preview. How the builder's own list differs is at the end of this section.

### Primary objectives (11)

| # | Site | Kind | Grid reference | From |
|---:|---|---|---|---|
| 1 | Starostwo Powiatowe w Sejnach | county office | 34U FE 5374 9773 | OpenStreetMap way 260509800 |
| 2 | Komenda Powiatowa Policji w Sejnach | county police headquarters | 34U FE 5371 9758 | OpenStreetMap way 500657653 |
| 3 | Jednostka Ratowniczo-Gaśnicza Państwowej Straży Pożarnej w Sejnach and Komenda Powiatowa Państwowej Straży Pożarnej | fire service headquarters | 34U FE 5373 9800 | OpenStreetMap node 1870563327; OpenStreetMap node 1870563355 |
| 4 | Bridge on DK16 | main road bridge over the Marycha | 34U FE 5460 9367 | OpenStreetMap way 195183887 |
| 5 | Bridge on Powstańców Sejneńskich (road 653) | road bridge over the Marycha | 34U FE 5384 9767 | OpenStreetMap way 260603924 |
| 6 | Bridge on Wileńska | road bridge over the Marycha | 34U FE 5350 9818 | OpenStreetMap way 260514517 |
| 7 | Bridge on road 651 | road bridge over the Marycha | 34U FF 4987 0107 | OpenStreetMap way 195201868 |
| 8 | Bridge on Łąkowa | road bridge over the Marycha | 34U FE 5301 9884 | OpenStreetMap way 195180279 |
| 9 | Urząd Gminy Sejny | rural commune office | 34U FE 5363 9754 | OpenStreetMap way 261144180 |
| 10 | Stacja elektroenergetyczna "Sejny" 110/20kV | substation | 34U FE 5261 9812 | OpenStreetMap way 309784413 |
| 11 | Urząd Miasta Sejny | town hall | 34U FE 5359 9834 | OpenStreetMap node 14377759243 |

### Secondary objectives (16)

| # | Site | Kind | Grid reference | From |
|---:|---|---|---|---|
| 12 | Fuel station | fuel station | 34U FE 4888 9797 | OpenStreetMap node 4854208341 |
| 13 | Fuel station | fuel station | 34U FE 5284 9857 | OpenStreetMap node 2671866821 |
| 14 | Full Tank | fuel station | 34U FE 5446 9779 | OpenStreetMap node 2958986786 |
| 15 | MOL | fuel station | 34U FE 5437 9781 | OpenStreetMap node 2958986787 |
| 16 | Orlen | fuel station | 34U FE 5277 9820 | OpenStreetMap node 2671385941 |
| 17 | Mobile phone mast | mobile phone mast | 34U FE 5132 9855 | OpenStreetMap node 4828511433 |
| 18 | Poczta | post office | 34U FE 5358 9788 | OpenStreetMap way 260509319 |
| 19 | Bridge on a farm track | road bridge over the Marycha | 34U FF 4875 0104 | OpenStreetMap way 490656482 |
| 20 | Bridge on a minor road | road bridge over the Marycha | 34U FE 5378 9528 | OpenStreetMap way 1447097204 |
| 21 | Bridge on a residential street | road bridge over the Marycha | 34U FF 5053 0081 | OpenStreetMap way 316174593 |
| 22 | Junction of DK16 and road 663 | road junction | 34U FE 5437 9326 | BDOT10k roads |
| 23 | Junction of DK16, road 653 and road 1176B | road junction | 34U FE 5757 9805 | BDOT10k roads |
| 24 | Junction of road 651 and road 653 | road junction | 34U FE 5266 9820 | BDOT10k roads |
| 25 | Junction of road 653, road 663 and 4 county roads | road junction | 34U FE 5372 9769 | BDOT10k roads |
| 26 | Powiatowy Zarząd Dróg w Sejnach | roads authority | 34U FE 5416 9779 | OpenStreetMap node 12007480191 |
| 27 | Telecom mast | telecom mast | 34U FE 5022 9471 | OpenStreetMap node 4950715062 |

### Tertiary objectives (18)

| # | Site | Kind | Grid reference | From |
|---:|---|---|---|---|
| 28 | Footbridge | footbridge over the Marycha | 34U FE 5359 9808 | OpenStreetMap way 260758245 |
| 29 | Ford | ford | 34U FE 5172 9378 | OpenStreetMap way 178771957 |
| 30 | Ford | ford | 34U FE 5503 9442 | OpenStreetMap way 1559304442 |
| 31 | Hill 150 | high ground | 34U FE 5281 9574 | GUGiK NMT: 149.7 m above sea level, 16 m above the saddle to higher ground |
| 32 | Hill 155 | high ground | 34U FF 5722 0291 | GUGiK NMT: 154.5 m above sea level, 15 m above the saddle to higher ground |
| 33 | Hill 156 | high ground | 34U FF 4887 0290 | GUGiK NMT: 155.6 m above sea level, 21 m above the saddle to higher ground |
| 34 | Hill 157 | high ground | 34U FF 5511 0263 | GUGiK NMT: 157.3 m above sea level, 18 m above the saddle to higher ground |
| 35 | Hill 159 | high ground | 34U FE 5001 9560 | GUGiK NMT: 159.4 m above sea level, 26 m above the saddle to higher ground |
| 36 | Hill 159 | high ground | 34U FF 5774 0036 | GUGiK NMT: 159.2 m above sea level, 18 m above the saddle to higher ground |
| 37 | Hill 160 | high ground | 34U FE 5653 9394 | GUGiK NMT: 160.5 m above sea level, 25 m above the saddle to higher ground |
| 38 | Hill 166 | high ground | 34U FE 5771 9728 | GUGiK NMT: 166.3 m above sea level, 43 m above the saddle to higher ground |
| 39 | Junction of DK16 and road 1175B | road junction | 34U FE 5592 9582 | BDOT10k roads |
| 40 | Junction of road 653 and road 2580B | road junction | 34U FE 5404 9774 | BDOT10k roads |
| 41 | Junction of road 653 and road 2584B | road junction | 34U FE 5302 9808 | BDOT10k roads |
| 42 | Junction of road 653 and road 2587B | road junction | 34U FE 5352 9798 | BDOT10k roads |
| 43 | Junction of road 653 and road 2589B | road junction | 34U FE 5338 9812 | BDOT10k roads |
| 44 | Ochotnicza Straż Pożarna w Sejnach | volunteer fire station | 34U FE 5371 9800 | OpenStreetMap node 7663354668 |
| 45 | Ochotnicza Straż Pożarna w Żegarach | volunteer fire station | 34U FF 5758 0126 | OpenStreetMap way 820864452 |

### Protected sites (19)

| # | Site | Kind | Grid reference | From |
|---:|---|---|---|---|
| 46 | Cemetery | cemetery | 34U FE 5414 9834 | OpenStreetMap way 260785925 |
| 47 | Cmentarz staroobrzdowy w Olszance gm. Sejny | cemetery | 34U FE 5727 9756 | OpenStreetMap way 309899198 |
| 48 | Cmentarz staroobrzedowy w Iwanówce gm. Giby | cemetery | 34U FE 5251 9380 | OpenStreetMap way 309917518 |
| 49 | Cmentarz staroobrzędowy w Posejance gm. Sejny | cemetery | 34U FE 5367 9521 | OpenStreetMap way 309905511 |
| 50 | Dawny cmentarz żydowski | cemetery | 34U FE 5338 9673 | OpenStreetMap way 1454560329 |
| 51 | Cemetery and Kaplica cmentarna | cemetery and chapel | 34U FE 5401 9843 | OpenStreetMap way 260785921; OpenStreetMap way 493885005 |
| 52 | Church | church | 34U FF 5759 0137 | OpenStreetMap way 452150000 |
| 53 | Kościół pw. Matki Boskiej Częstochowskiej | church | 34U FE 5329 9799 | OpenStreetMap way 260845722 |
| 54 | Szpital Powiatowy im. Doktora Edwarda Rittlera w Sejnach | hospital | 34U FE 5369 9883 | OpenStreetMap way 1199998347 |
| 55 | Żłobek Miejski w Sejnach | kindergarten | 34U FE 5335 9794 | OpenStreetMap node 10852898728 |
| 56 | Memorial, Bazylika Kolegiacka Nawiedzenia Najświętszej Maryi Panny and Klasztor podominikański | memorial, church and monastery | 34U FE 5331 9819 | OpenStreetMap node 9001720543; OpenStreetMap way 177368638; OpenStreetMap relation 11043762 |
| 57 | Pomnik Powstania Sejneńskiego | monument | 34U FE 5372 9776 | OpenStreetMap node 2660084687 |
| 58 | Antoni Baranowski, Bóg Honor Ojczyzna and Pamięci Ofiar Katastrofy Lotniczej Pod Smoleńskiem | monument and memorial | 34U FE 5340 9815 | OpenStreetMap node 7775375886; OpenStreetMap node 14377845932; OpenStreetMap node 14377846888 |
| 59 | Muzeum Ziemi Sejneńskiej im. Romualda Jałbrzykowskiego, Biała Synagoga w Sejnach, Dom Talmudyczny and Dawna szkoła hebrajska | museum, synagogue and historic building | 34U FE 5365 9785 | OpenStreetMap node 8010920099; OpenStreetMap way 260509303; OpenStreetMap way 260509312; OpenStreetMap way 260509316 |
| 60 | School | school | 34U FE 5757 9792 | OpenStreetMap way 452091246 |
| 61 | Szkoła Podstawowa im. Majora Henryka Dobrzańskiego "Hubala" w Sejnach | school | 34U FE 5356 9877 | OpenStreetMap way 452095769 |
| 62 | Zespół Szkół Centrum Kształcenia Rolniczego im. Stanisława Staszica w Sejnach | school | 34U FE 5291 9804 | OpenStreetMap way 261430435 |
| 63 | Zespół Szkół Ogólnokształcących | school | 34U FE 5290 9826 | OpenStreetMap way 261588333 |
| 64 | Szkoła Podstawowa im. Majora Henryka Dobrzańskiego "Hubala" w Sejnach, Przedszkole Miejskie im. Marszałka Józefa Piłsudskiego w Sejnach and School | school and kindergarten | 34U FE 5309 9795 | OpenStreetMap node 9295745065; OpenStreetMap node 9295745066; OpenStreetMap way 261447219 |

The builder's own list is the same as `sites.toml`.

## Placeholders

- **T1, buildings' heights.** Where the middle of at least one 5 m cell lies inside a building and the surface model rises at least 2.5 m there, the highest such cell gives the height. Otherwise each floor counts 3 m and the roof 1.5 m.
- **T2, tiers by kind of site.** County, town and commune offices, the county police and fire service headquarters, the 110 kV substation, bridges on main roads and road bridges over a river on secondary and tertiary roads are primary. Road bridges over a river on lesser roads, masts, fuel stations, the post office and the roads authority are secondary. Volunteer fire stations, footbridges over a river and fords are tertiary. Hospitals, places of worship, schools, kindergartens, museums, cemeteries, memorials, monuments, monasteries and historic buildings are protected. Sites of one tier within 60 m of each other are one site.
- **T3, high ground.** The 8 hills that rise most above the lowest ground joining them to higher ground, if they rise at least 15 m, are tertiary objectives.
- **T4, road junctions.** Where a national or voivodeship road meets another national, voivodeship or county road is an objective: secondary when both are national or voivodeship roads, else tertiary. Meeting points within 150 m are one junction.
