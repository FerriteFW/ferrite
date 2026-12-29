# Dutch (nl): notes for the native checker

Drafts, December 28, 2026. `nl.csv` has 158 terms: 77 sourced, 28 kept in English, 53 guesses. Sources: Dutch exam papers, Dutch
manuals (Standard Horizon, Midland, Garmin, President), Dutch and Flemish club and ham pages. Icom, Yaesu and Alinco: no Dutch
handheld manual found. Kenwood's Dutch TH-D74 and TH-D75 manuals turn up in searches, but the links now give 404: worth finding.

## Style
- **Form:** nouns for menu rows (Zendvermogen, Prioriteitskanaal), infinitives for actions, verb last (Kanaal opslaan, Alles wissen).
  No imperative in menus.
- **Address:** manuals say "u"; clubs and the AnyTone guide say "je". Avoid both in menus; "je" suits Ferrite's help. Never mix them.
- **Capitals:** first word only. Compounds are one word (toetsvergrendeling, noodfrequentie); with an abbreviation, a hyphen (CTCSS-toon).
- **Numbers:** prose uses both 145,225 and 145.100 MHz; radios and their manuals use the point. Keep the point for frequencies.
- **Date and time:** day first: 26-01-2025 in the Netherlands, 10/07/2026 in Flanders. 24 hours.
- **Letters beyond ASCII:** é è ê ë ï ö ü á à ó ô ç î û and capitals É È Ê Ë Ï Ö Ü Á À Ó Ô Ç Î Û. Everyday ones: é ë ï ö ü (één, geïnverteerd,
  coördinaten). "ij" is two plain letters, capital IJ (IJking, never Ij): no special glyph.
- **Plurals:** two forms, one and many (1 kanaal, 2 kanalen); 0 takes the many form. Endings are irregular (-en, -s, 's), so whole words, no
  glued ending. After a number, uur and jaar stay singular (3 uur), but minuten and seconden don't.
- **Adjectives:** -e before most nouns (originele firmware, but origineel bestand). States after a noun don't change (is uit, gehoord).
- **Length:** the terms average about a quarter longer than English. Long compounds hurt most (toetsvergrendeling 18, achtergrondverlichting 22).

## Netherlands and Flanders
One text can serve both. Callsign is the real split: **roepletters** (NL) and **roepnaam** (BE, and marine radio); "call" is understood by all.
The official words for repeater differ (relaisstation NL, omzetter BE); hams in both say repeater, also relais.

## README questions
1. **Weather, ACARS, programme types, DSC:** DSC has official Dutch words (nood, spoed, veiligheid, routine): translate. US weather alerts have no
   Dutch equal: KNMI uses code geel, oranje and rood, with no "watch" level. Keep those in English. ACARS and programme types: no radio source found.
2. **Mic-E status:** no Dutch version seen; the Dutch APRS pages keep the English terms around it. Keep English.
3. **Quick messages:** offer Dutch, but keep English available. A Flemish beginner site says international traffic runs in simple English, and
   144.800 MHz crosses borders. The prediction dictionary: off in Dutch until there is one.
6. **Status marks and N S E W:** keep SCN, LOW, SPK, RX, TX. Dutch compass letters are N O Z W, and **O is east (oost)**, the
   opposite of French O (ouest). Keep N S E W unless a speaker insists. (Compass letters are my knowledge, not sourced.)

**What radios here do:** the Dutch Standard Horizon and Midland manuals explain an English menu ("CHANNEL SETUP", "SCAN TYPE", "SQL").
Garmin's VHF 315 has a language setting, but its Dutch manual still prints English menu names. The Flemish AnyTone guide advises leaving
the radio in English, because manuals and forums do. So keep the English ham words, and make switching back to English easy.

## Check these ten first
1. **slot:** in Dutch a lock. "Slot A" beside key lock is a real trap; "ontvanger A" or "RX A"?
2. **squelch:** kept in English; Midland and the exam also write ruisonderdrukking / ruisonderdrukker.
3. **callsign:** roepletters, roepnaam or call?
4. **squelch tail and tail removal:** "ruisstaart" is a guess; nothing found.
5. **event log:** logboek is also the ham's QSO log; "Log"?
6. **watch / dual watch:** English, or tweekanaalsbewaking? And is "dubbele scan" clear beside it?
7. **talk permit:** "vrijgavetoon" is a guess.
8. **Dry TX:** "test-TX" is a guess; testuitzending means a real test on the air.
9. **home / home channel:** startscherm, voorkeuzekanaal, or HOME?
10. **relay / repeater output:** relais is the switch and also a repeater; "Uit" means both output and off.
