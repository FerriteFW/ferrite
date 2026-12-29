# Spanish (es): neutral Latin American, Spain noted

Draft for a native ham to check. Terms are in `es.csv`. "Checked" below means the manuals I opened; "own knowledge" has no source.

## Menus
- **Rows and titles:** nouns (Volumen, Escaneo, Potencia). Yaesu and Kenwood Spanish manuals name settings this way.
- **Key hints and actions:** infinitive (Borrar, Omitir, Buscar). It avoids choosing between tú, usted and vos, which matters across Latin America.
- **Help and warnings:** usted, as in every brand manual checked (Pulse, Gire, Presione). Garmin Latin America uses tú, so tú is possible, but not vos.
- Capital on the first word only. Questions and exclamations open with ¿ and ¡.
- Leave out "el / la" in rows. Slots, codes and modes stay in letters.

## Numbers and dates
- Spain, Argentina, Chile, Colombia: decimal comma. Mexico, Central America and the Dominican Republic: decimal point (own knowledge).
- Icom's Spanish manuals print 14,025 MHz; Baofeng's and the Mexican repeater list print 145.600; Yaesu's FT2D manual mixes both. Hams type and read a point on the radio itself.
- Suggestion: **keep the point in frequencies everywhere**; one behaviour for all of Spanish.
- Dates: day first, 28/12/2026 or 28 dic (own knowledge). 24-hour clock. Months and weekdays are lower case.

## Letters beyond ASCII
á é í ó ú ü ñ Á É Í Ó Ú Ü Ñ ¿ ¡ º ª

- Ü is real here (Ambigüedad). º is only for "N.º"; ª is rare. « » are not needed: use "".
- Accents stay on capitals. Code that makes capitals must handle these letters (README lists it as ASCII only).

## Plurals
- Two forms: 1, and everything else (0 too): 1 canal, 0 canales, 5 canales. Vowel + s, consonant + es.
- The accent can move or go: estación / estaciones, transmisión / transmisiones. So whole words, never a glued "s".
- Gender runs through adjectives: la repetidora está apagada, el slot está apagado. "Sent", "None", "Off" need one text per use.
- "ago" goes first: hace 5 min.

## Length
The full terms in `es.csv` are about 35 % longer than the English ones (counted by script). Hints of 4 to 6 letters are the problem: Back, open, Skip. Expect 20 to 30 % for help texts (own estimate).

## README questions
1. **Alert names, ACARS, FM types, DSC.** DSC: translate, the ITU texts are official Spanish (socorro, urgencia, seguridad, rutina). Weather: the US service has official words (aviso = warning, vigilancia = watch), so translation is possible, but the radio must keep the two levels apart; research reported by NOAA found "aviso" lacks urgency and proposes "alerta", but the NWS has not changed it (noaa.gov/node/11031). ACARS and FM programme types: no evidence found; I would keep ACARS in English.
2. **Mic-E status.** Kenwood's Spanish TH-D72 manual keeps Off Duty, Enroute in English, because the radio shows them so. Yaesu's FT2D manual translates them (Fuera de servicio, En ruta, En servicio, Volviendo, Ocupado, Especial, Prioridad, EMERGENCIA). Both work: keep English, or use Yaesu's words.
3. **Quick messages.** No evidence on how radios do it. Spanish hams write to each other in Spanish, so translated messages are natural (own knowledge). Accents may not survive on other APRS radios: send them without. Prediction: off, or its own dictionary.
6. **Status marks and compass.** Keep SCN, DRY, LOW, SPK, RX, TX. The FT2D shows N and S for latitude. West is O in Spanish, but O also looks like zero; hams know W from grid and APRS positions (own knowledge). I found no radio showing O. Keep N S E W.

**What radios sold there do:** none of the ham radio manuals checked shows a Spanish menu. The Yaesu FT2D offers Japanese and English; the Icom IC-705 shows English, or Japanese. The Spanish manuals print the English menu name with Spanish beside it. So hams know the English words, and a Spanish ham menu has no fixed model to copy. Business radios are the nearest one: Motorola's Latin American SL500e guide has a language setting and gives its menu items in Spanish (Zona, Borrar, Contactos).

## Two dialects
| | Latin America (main form) | Spain |
| --- | --- | --- |
| repeater | la repetidora | el repetidor |
| press / hold | presionar / mantener presionado | pulsar / mantener pulsado |
| knob | la perilla | el mando |
| monitor (verb) | monitorear | monitorizar |
| decode | decodificar | descodificar or decodificar |
| narrow | angosta or estrecha | estrecha |
| noise floor | piso de ruido | suelo de ruido (guess) |

One Spanish build is enough: each side understands the other. Repetidora / repetidor is the one people will comment on.

## Words that collide
- **cola:** squelch tail, repeater hang time, and message queue.
- **marcador:** scope marker and DTMF dialer.
- **vigilancia:** weather watch and Icom's dual watch.
- **aviso:** weather warning and an ordinary notice.
- **localizador:** grid locator, and Yaesu's name for its pager function.
- **paquete:** APRS packet; so not for the text pack.

## Check these 10 first
1. **squelch:** Squelch, or silenciador as in the manuals?
2. **scan:** Escaneo, against exploración, rastreo, escaneado.
3. **slot:** Slot, Receptor or Banda? No radio there has three.
4. **repeater:** repetidora for the main form?
5. **offset, shift:** Offset in short places, Desplazamiento in full?
6. **dual watch and Dual scan:** Doble recepción and Escaneo VHF+UHF: far enough apart?
7. **squelch tail and hang time:** cola for both?
8. **sidetone:** Tono lateral or efecto local?
9. **Dry TX:** no ham word found.
10. **hold, tap:** presionar or pulsar?

Short forms such as "Gan. mic", "Sinc.", "Transp.", "Aj. fino", "B. aérea" and "TX ampl." are my own cuts, not ham usage: check them too.
