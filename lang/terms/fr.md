# French (France and Canada): notes for the word list

Drafts for a native speaker. One version can serve both countries; the real splits are below. Statuses are in `fr.csv`.

## Where France and Canada differ

| English | France | Canada | I would use |
| --- | --- | --- | --- |
| repeater | relais | répéteur (ISED exam, clubs) | répéteur: French Yaesu and Baofeng manuals print it too, and "relais" is needed for the part inside the radio |
| grid square | locator | grille (ISED) | locator, but ask a Quebec ham |
| callsign | indicatif | indicatif d'appel | indicatif |
| packet | trame, paquet | paquet (ISED) | trame, or paquet if Quebec objects |
| LED | LED | DEL | voyant |
| pager | bipeur | téléavertisseur (from memory) | bipeur |
| timeout | anti-bavard | minuterie (ISED) | TOT on screen |
| weather warning / watch | vigilance (another system, from memory) | avertissement / veille | the Canadian words |

If one term must follow the project's country, repeater already does.

## Style
- **Menu rows and titles: nouns** (Balayage, Réglage du squelch). **Key hints: infinitive** (Effacer, Écouter). No "tu"; "vous" only in full sentences ("Appuyez sur PTT"). French Yaesu and Icom manuals address the reader as "vous" and head sections with nouns.
- Sentence case. Capitals keep their accents (É, À). A space goes before `:` `;` `?` `!`; it costs one character.
- Avoid adjectives after a name ("Slot B désactivé"): prefer "Slot B : arrêt". It avoids gender.

## Numbers and dates
- Text uses a decimal comma (Icom IC-705 manual, French and Quebec club pages). Yaesu's French manual and the F5GVA satellite list print a point, and the radios show the point. Keep the point for frequencies; a comma elsewhere is optional.
- 24-hour clock. France writes day/month/year; Canada officially writes 2026-12-28, which suits both. Space before units (5 kHz) and before % (from memory).

## Letters beyond ASCII
à â ç é è ê ë î ï ô ù û ü ÿ œ æ and À Â Ç É È Ê Ë Î Ï Ô Ù Û Ü Ÿ Œ Æ, plus « » ’ and °. The csv itself needs only à â ç é è ê ï ô À É. ÿ, æ and ü are very rare. Capitals made in code must handle é to É.

## Plurals and length
- Two forms; **0 and 1 are singular** (0 canal, 1 canal, 2 canaux), unlike English for 0. "canal/canaux" is irregular, so whole words are needed, never a glued "s".
- Length: the 117 single terms here average about 36 % longer than the English (translation, not short form). I did not measure whole sentences.

## README questions
1. **Weather, ACARS, FM types, DSC: translate weather and DSC.** Environment Canada has French names for the SAME codes (archived list), and the CRR marine manual has détresse, urgence, sécurité, routine. Its tornado warning is "Alerte de tornade", not "Avertissement". Weatheradio Canada closed on March 16, 2026, according to a search summary of Environment Canada's pages (I could not open the notice), so these names matter mostly near the US border. FM types: a Denon French manual is reported to translate them (search summary only). ACARS labels: no French source found; keep English.
2. **Mic-E status: keep English.** Yaesu's French FTM-300DE manual lists Off Duty, En Route, In Service and EMERGENCY! untranslated.
3. **Quick messages: French text, editable.** No evidence of radios with French canned messages; this is opinion. Abbreviations such as 73 and QSL stay. Typing prediction: off, or a French dictionary.
6. **Status marks: keep SCN, DRY, LOW, SPK; N, S, E and O for west.** Yaesu's French manual leaves screen abbreviations in English. West is "O" in French (from memory); coordinates in APRS and on Yaesu stay W/E. Keep W inside coordinates and use O only on a compass, or keep W everywhere for safety.

**What radios do:** the French Yaesu, Icom and Baofeng manuals I read describe menus that remain English on the screen. A French screen is unusual, so hams know the English marks well.

## Ten terms to check first
1. repeater: répéteur or relais
2. slot: keep "slot", or "récepteur A/B/C"
3. squelch tail: "queue de squelch" (guess)
4. Dry TX: "TX à blanc" (guess)
5. dual scan / dual watch: "double balayage" / "double veille", and "veille" also being the weather watch
6. grid square: locator or grille
7. squelch open in 4 characters: no usual short form
8. talk permit: "autorisation de conversation", short "Permission"
9. crossband repeater: "répéteur crossband" or "transpondeur"
10. waterfall: cascade, chute d'eau or waterfall
