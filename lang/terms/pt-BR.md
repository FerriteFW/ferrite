# Brazilian Portuguese (pt-BR): notes for the reviewer

Drafts made on December 28, 2026. 158 terms: 96 sourced, 26 English kept, 36 guesses. "Sourced" means a script found the word in the page or PDF named; where only part of a row was seen, the note says so.

**About the sources.** Many of the Icom, Yaesu and Kenwood manuals in Portuguese used here are translations hosted by hams (PU1XTB's page), not files from the makers. The IC-2820H one names a translation company and the FT-817ND one a ham. Several share the same wording, so agreement between them may be one translator's habit. Motorola, Vertex, Garmin and Intelbras texts are the makers' own. No LABRE repeater list, DECEA or REP glossary was found that settled a term.

## Style

- **Menu rows:** nouns, without an article ("Economia de bateria", "Passo"). Key hints: infinitive ("Pular", "Limpar", "Sair"), as on Garmin's VHF 315 (SAIR, IGNORAR, SALVAR CANAL).
- **Help and dialogues:** the polite imperative with "você" ("Pressione", "Gire", "Segure"). Every manual does this. No "tu", no "o senhor".
- **Numbers:** the regulator writes a comma (144,000 MHz). Ham manuals and repeater lists nearly all write a point (145.310), and so do the radios. Keep the point for frequencies. A comma for other decimals is correct, but mixing the two on one screen is worse than a point everywhere.
- **Dates:** day/month/year, 24-hour clock (own knowledge).
- **Letters beyond ASCII:** á à â ã ç é ê í ó ô õ ú and Á À Â Ã Ç É Ê Í Ó Ô Õ Ú, plus º and ª ("Nº", "1ª"). ü only in old texts: no need.
- **Plurals:** two forms, one and many. 0 and 1 normally take the singular ("0 canal" is accepted, "0 canais" is common). Endings change: canal/canais, tom/tons, estação/estações. Gluing on an "s" fails. Participles need gender and number (enviado, enviada, enviados, enviadas).
- **Length:** the terms here came out about 30 % longer than English.

## Brazil and Portugal

One file does not serve both well. Main differences (Brazil / Portugal): repetidora / repetidor, varredura / varrimento or scanning, tela / ecrã, registro / registo, recepção / receção, beacon / baliza, decodificador / descodificador, salvar / guardar, S-meter / S-metro. Portugal also uses "a transmitir", not "transmitindo". The VX-8R manual used here is European Portuguese.

## README questions

1. **Weather alerts, ACARS, FM programme types, DSC.** DSC: translate; socorro, urgência, segurança and rotina are in Garmin's pt-BR radio manual. Weather: SAME covers the US and Canada only, and no Brazilian pair matches warning and watch (INMET issues "avisos", Defesa Civil "alertas"), so keep the English event names. ACARS labels: keep English (guess). FM programme types: no Portuguese list found; undecided.
2. **Mic-E status names.** Keep English. The Portuguese VX-8R manual leaves Off Duty, En Route and the rest as they are.
3. **Quick messages.** Translate, but let the user edit them: Brazilian traffic is in Portuguese. Motorola's pt-BR guide calls them "texto rápido". No evidence found of what APRS radios sold in Brazil send by default. Typing prediction off until there is a Portuguese word list.
6. **Status marks and N, S, E, W.** Keep SCN, LOW, SQL, TOT, RX, TX: radios sold in Brazil show English marks, and the Portuguese manuals explain them without replacing them. DRY says nothing to a Brazilian and needs a help line. West is Oeste (O), east is Leste (L); no source showed which letters Brazilian users expect on a radio. Suggestion: keep W and E, since "O" looks like zero.

## Check these ten first

1. **warning / watch:** alerta / aviso, or leave in English?
2. **band and range:** "banda" for band so that "faixa" can mean a scan range; hams often say "faixa" for band.
3. **squelch:** kept in English; the manuals say "silenciador".
4. **watch, dual watch:** supervisão dupla, dual watch, recepção dupla or monitoramento duplo? And is "varredura dupla" (Dual scan) clearly different?
5. **squelch tail and tail removal:** "chiado final" is a guess; "rabicho" is taken by the repeater's hang time.
6. **Dry TX:** "TX simulada".
7. **Low Power Mode and Battery Save:** too alike in Portuguese; neither may say "baixa potência".
8. **waypoint:** "ponto", "waypoint" or Garmin's "ponto de parada".
9. **slot:** kept as "slot"; other radios say banda A/B.
10. **airband:** "faixa de aviação" or "banda aérea".
