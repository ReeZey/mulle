# data.cst — the save cast

Two copies:

| Copy | State |
|---|---|
| `CD/DATA/DATA.CST` | **Pristine template**: `UsersDB = []`, no user record |
| `Data/Data.cst` (install) | **Played**: `UsersDB = ["hejsan"]` plus a user record member (car with 12 parts, junk-pile layout, 1 car built) |

Format: a D6 external cast, `XFIR`/`MC95`, little-endian, unprotected. It holds only `STXT` field members with serialized Lingo lists. `MulleGlobals` (in the `00` cast) reads them with `value(the text of member "XxxDB" of castLib "data")` and writes them back with `string(...)` + `save(castLib "data")`. **The file must be writable at runtime.**

## Named members (from the CASt chunks)

`PartsDB`, `ExternalPartsDB`, `UsersDB`, `WorldsDB`, `mapsDB`, `ObjectsDB`, `MissionsDB`, `CustomRacingDB`, `CustomRacingField1`, `CustomRacingField2`. In the played copy there is also one member per user, holding that user's record.

Text contents seen (pristine copy):

| Content | Probable member |
|---|---|
| `[#Postal:[], #JunkMan:[13, 20, …], #Destinations:[…], #Random:[…]]` | ExternalPartsDB: where non-junk parts come from |
| `[1, 2, 3, 4, 6, … 307]` (~290 ids) | PartsDB: valid part IDs (the part data itself lives in `CDDATA.CXT`) |
| `[]` | UsersDB |
| `["Da Hood"]` | WorldsDB |
| `[1 … 30]` minus a few | mapsDB |
| `[1..28]` minus 13 and 27 | ObjectsDB? |
| `[1,2,5,7,3,8,4,6]` | MissionsDB? (order) |
| `36:50 MIA M`, `25:60 FIGGE F` | CustomRacingField1/2: racing-track records (driver Mia, Figge) |
| `[186: "MIA", 232: "FIGGE"]` | CustomRacingDB |

## User record (played copy)

```lingo
[#userId: "hejsan",
 #car: [#parts: [1, 82, 133, 152, 7, 123, 3, 205, 12, 144, 141, 307],
        #name: "Ny bil", #medals: [], #cacheList: [:]],
 #junk: [#Pile1: [66: point(296,234), 178: point(570,255)], … #Pile6: […],
         #shopFloor: [29: point(225,402), 153: point(438,405)], #yard: [:]],
 #nrOfBuiltCars: 1, #saves: [], #completedMissions: [], #ownStuff: [#Visited83: 0],
 #myLastPile: 6, #gifts: [], #toYardThroughDoor: 0, #givenMissions: [],
 #figgeIsComing: 1, #missionIsComing: 1]
```

The game model: a car is a list of part IDs. Junk piles 1–6 (`02`), the shop floor (`03`) and the yard (`04`) hold parts at screen positions. There are missions, medals and gifts. `#myLastPile` is what `UNLOAD` uses to return to the right pile.

## Saved cars (`Bilar\`)

Separate from the cast: `06.DXR` writes each car as a text file (serialized list) with FileIO, and reads them back through `getNthFileNameInFolder`.
