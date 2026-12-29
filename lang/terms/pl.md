# Polish (pl): notes for the native speaker

Draft of December 28, 2026. `pl.csv`: 98 terms sourced, 12 kept in English, 48 guesses. "Sourced" means the word was seen in a Polish radio text; the short forms with a full stop are mine unless noted, and need a check.

**Main sources:** the free library of PZK, the national ham society (Biblioteka Polskiego Krótkofalowca): a ham dictionary, an APRS book, a Polish Yaesu FTDX10 manual, a Polish Wouxun manual and equipment tests. Nearly all are by one author (OE1KDA), whose wording is careful and a bit bookish. Checked against Świat Radio, the PZK repeater list, and Polish Baofeng, Motorola, President and Garmin manuals.

## Style

- **Menu rows and titles: nouns.** Krok strojenia, Blokada klawiszy, Ograniczenie czasu nadawania. All the manuals do this.
- **Key hints: short imperative, second person singular** (Zapisz, Pomiń, Wróć). Manuals from Motorola and Baofeng: "Naciśnij i przytrzymaj". PZK books: "należy nacisnąć" (one should press), too long and stiff for a screen.
- **Never "Pan/Pani".** Address the user directly or leave the person out. Avoid past tense with the user as subject (wysłałeś / wysłałaś): use "wysłano".
- **Case:** only the first word gets a capital (Kanał priorytetowy).

## Numbers and dates

- **Decimal comma** in running text (12,5 kHz; 600 kHz). **Frequencies on radios and in the repeater list use a point** (439.25000), so keep the point for frequencies.
- Dates: 28.12.2026, day first. 24-hour clock. Metric units.

## Letters beyond ASCII

ą ć ę ł ń ó ś ź ż and Ą Ć Ę Ł Ń Ó Ś Ź Ż: 18 in all. Quotation marks „ ” are good to have. Capitals made in code must cover these (zone names: "Łódź" to "ŁÓDŹ"). Do not drop the accents: some words change.

## Plurals: three forms

| Number | Form | Example |
| --- | --- | --- |
| 1 only | one | 1 kanał, 1 strefa, 1 pasmo |
| ends in 2, 3, 4, but not 12, 13, 14 | few | 2 kanały, 23 strefy, 4 pasma |
| all others: 0, 5 to 21, 25 to 31 | many | 5 kanałów, 12 stref, 21 pasm |

21 takes "many", unlike Russian. A decimal takes the genitive singular: 1,5 kanału. Forms for each counted word are in the notes of `pl.csv`.

Adjectives and participles agree with their noun: odebrany kanał, odebrana wiadomość, odebrane stacje. "Wł." and "Wył." (on, off) avoid that problem and are the usual labels.

## Length

The simple terms in the table came out about 40 % longer than in English (113 terms, full form). The worst: digipeater, squelch and busy lockout. Use SQL, digi, TOT, RIT, PTT where room is short: they are printed on every radio.

## README questions

1. **Alert names, ACARS, programme types, DSC:** keep English for SAME alert names and ACARS labels (not used in Poland; no Polish set found). A watch has no Polish twin: IMGW, the weather service, has one word (ostrzeżenie) with levels 1 to 3. DSC: Polish words exist (niebezpieczeństwo, pilna, bezpieczeństwo) in the official SOLAS text. A search extract of the regulator's exam items showed URGENCY, SAFETY, DISTRESS in English, but the files now give "not found". Suggest Polish with the English word beside it. Programme types: no evidence found.
2. **Mic-E status names:** keep English. No Polish version was found in the PZK APRS book.
3. **Quick messages:** offer Polish ones. The PZK C4FM book shows Yaesu's prepared messages in Polish (Dobranoc, Jestem w drodze). Without accents on the air: APRS text is safest in ASCII ("Jestem w drodze" needs none). Polish hams may want English ones for contacts abroad. An English typing dictionary is no use for Polish.
6. **Status marks:** keep SCN, DRY, LOW, SPK. The Polish manuals for Wouxun, President and the FTDX10 leave the marks on the display in English and explain them in Polish. N, S, E, W: keep; the PZK APRS book uses them. (Weather reports in Polish use other short forms, but not radios.)

**Radios sold there:** I found no ham radio with a Polish menu. The normal case is an English screen and a Polish manual, so Polish users know the English abbreviations.

## Ten terms to check first

1. **slot:** slot, tor (A, B) or VFO A/B? Not "szczelina" (DMR).
2. **squelch tail:** "ogon" was not seen in a Polish text; the Baofeng manual says "ton końcowy".
3. **offset, shift:** odstęp (PZK) or przesunięcie (Baofeng)?
4. **scan:** skanowanie (manuals, Świat Radio) or przeszukiwanie (PZK)?
5. **beacon** (a guess: the page it came from did not open): beacon, or radiolatarnia as in the PZK book?
6. **digipeater, repeater, relay:** PZK books use "przekaźnik" for all three. Is digi / przemiennik / retransmisja clear?
7. **heard:** odebrane or słyszane?
8. **mode:** "emisja" for FM and SSB, "tryb" for a way of working. Does the split feel right on a menu?
9. **distress:** niebezpieczeństwo, or "ALARM DSC" as the title?
10. **Dual scan next to dual watch:** "Skanowanie VHF+UHF" and "Podwójny nasłuch": is the difference clear?
