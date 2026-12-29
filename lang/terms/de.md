# German (de): notes for Ferrite

Drafts for a native speaker to check. `de.csv`: 158 terms: 89 sourced, 22 kept in English, 47 guesses. "Sourced" covers the main word; where a row's short form or second word is only a guess, its note usually says so.
"I think" below means my own knowledge, not a source.

## Style
- **Menus:** nouns for names (Suchlauf, Ablage, Tastensperre), the infinitive for actions (Löschen, Senden). No imperative, no "Sie". This matches the short headings in the Alinco and AnyTone manuals.
- **Help and questions:** manuals use "Sie" (Baofeng, Alinco, Icom) or an impersonal infinitive ("Taste lange drücken"; Yaesu mixes the two). The infinitive is shorter and avoids choosing between "Sie" and "du". The DARC course says "du".
- Nouns always take a capital; compounds are one word or hyphenated (RX-Filter, SSB-Patch).

## Numbers and dates
- German text uses a decimal comma (Alinco, Icom: 144,000 MHz), but the radios show a point (Yaesu's manual: the "Dezimalpunkt" blinks while a scan is stopped). Keep the point in frequencies; a comma is right only in running text.
- Dates: 28.12.2026, 24-hour clock (I think; also Austria and Switzerland). Yaesu's APRS lists show MM/DD even in German manuals, and that is easy to misread.

## Letters
- ä ö ü ß Ä Ö Ü. The capital ẞ is optional: SS is correct in capitals. Quotes „ and “ if the texts use them.
- Switzerland writes ss for ß, so a text with ss everywhere is right there and wrong in Germany and Austria.
- Capitals made in code must handle ä, ö, ü. ae, oe, ue is the known fallback, but looks dated.

## Plurals and length
- Two forms, one and many (0 takes many): 1 Kanal, 2 Kanäle. No fixed ending, so each noun needs both forms written out; many do not change (Treffer, Digipeater, Relais).
- "ago" goes in front: vor 5 min. After "vor" the plural takes -n: vor 2 Tagen.
- The main translations here are about 25 % longer than the English terms (counted over 149 rows). Single words can double (Speed: Geschwindigkeit), so use the short forms in menus.

## README questions
1. **Weather, ACARS, FM types, DSC.** DSC: translate; Not, Dringlichkeit, Sicherheit, Routine are the words on an SRC radio card. Weather: translate as help only; US alerts are not sent here, and "watch" has no exact German level (nearest: Vorabinformation, which the DWD says is not yet a warning). ACARS labels: keep English (I found no German source). FM programme types: German names are common on car radios (I think); not checked.
2. **Mic-E status:** keep English on screen. Yaesu's German APRS manuals print the English menu text with German in brackets: Off Duty (Nicht im Dienst). The German could go in the help.
3. **Quick messages:** Yaesu lets the user write them (8 texts of 16 characters), with an English example. Suggestion: ship them in German, editable, and keep umlauts out of what goes on the air, since other APRS radios may not show them (I think).
6. **Status marks and compass:** keep SCN, LOW, BUSY, SKIP, SQL; the German manuals of Icom, Yaesu and Midland show such marks in English. Compass: East is O (Ost) in German, not E. N, O, S, W is right for text, but O can be read as zero, and Icom's German manual keeps NE, E, SE for antenna direction. Suggestion: keep N, E, S, W.

**What radios sold here do:** the menus are mostly English. Yaesu FT3DE offers Japanese and English only, and Icom ID-5100E the same; their German manuals explain English menu items. So hams know the English menu words well. I found no German menu on a handheld, but did not check many brands.

## Traps
- **HF** in German means any radio frequency. The shortwave band is **KW**. "HF-Modus" would be wrong.
- **Relais** is both the repeater and the switch inside the radio. Call the switch Schaltrelais or KW-Relais.
- **Band** is both a frequency band and what other radios call a slot (Band A/B).
- **Quittungston** is the key beep, not the roger beep.

## Regions
Repeater: Relais in Germany and Switzerland, Umsetzer in an ÖVSV text from Austria, Repeater in every maker's manual. The other terms looked the same where I saw Austrian or Swiss pages, which were few.

## Check these ten first
1. slot: Slot, or Band A/B like other radios?
2. squelch tail: Rauschfahne (no source found)
3. repeater: Relais or Repeater, given the clash with the switch
4. squelch: Squelch or Rauschsperre in menus; auf / zu for open / closed
5. Dry TX: Senden ohne HF
6. talk permit: Sprechfreigabe
7. hang time and dwell: Nachlaufzeit and Haltezeit
8. Dual scan against Dual Watch: Dual-Suchlauf or Doppelsuchlauf
9. position ambiguity: Positionsungenauigkeit
10. skip and unskip: Skip, Auslassen, wieder scannen
