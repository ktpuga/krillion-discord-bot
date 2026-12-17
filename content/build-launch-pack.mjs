// Reproducible authoring source. The server imports generated JSON, never this script.
import { mkdirSync, writeFileSync } from 'node:fs';
import { fileURLToPath } from 'node:url';
import { join, dirname } from 'node:path';
const root = dirname(fileURLToPath(import.meta.url));
const tiers = ['plankton', 'clever', 'schooler', 'rare', 'deep', 'krillion'];
// Entries are ordered by editorial recall difficulty, not popularity statistics.
const q = (id, text, entries) => ({ id, text, answers: entries.map((entry, i) => {
  const [canonical, ...aliases] = entry.split('|');
  return { canonical, aliases, tier: tiers[Math.round(i * 5 / Math.max(entries.length - 1, 1))] };
}) });
const list = text => text.split(';');
const weeks = [
  [
    q('planets', 'Name one of the eight planets in our solar system. Use its English name.', list('Earth;Mars;Jupiter;Saturn;Venus;Mercury;Neptune;Uranus')),
    q('chess-pieces', 'Name a type of piece in standard chess, including pawns.', list('King|kings;Queen|queens;Pawn|pawns;Knight|knights;Rook|rooks|castle|castles;Bishop|bishops')),
    q('long-months', 'Name a Gregorian calendar month with 31 days.', list('January|jan;December|dec;July|jul;August|aug;March|mar;October|oct;May')),
    q('continents', 'Name a continent in the seven-continent model. Australia is the continent in this model.', list('Europe;Asia;Africa;North America;South America;Australia;Antarctica')),
    q('first-elements', 'Name an element with atomic number 1 through 10. Names or symbols count.', list('Oxygen|O;Hydrogen|H;Carbon|C;Helium|He;Nitrogen|N;Neon|Ne;Lithium|Li;Boron|B;Fluorine|F;Beryllium|Be')),
    q('greek-first', 'Name one of the first eight letters of the standard Greek alphabet (alpha through theta).', list('Alpha|α;Beta|β;Delta|δ;Gamma|γ;Theta|θ;Epsilon|ε;Zeta|ζ;Eta|η')),
    q('small-primes', 'Give a prime number smaller than 20. Digits or English words count.', list('2|two;3|three;5|five;7|seven;11|eleven;13|thirteen;17|seventeen;19|nineteen')),
  ],
  [
    q('dwarf-planets', 'Name one of the five dwarf planets officially recognized by the IAU: candidates do not count.', list('Pluto;Ceres;Eris;Makemake;Haumea')),
    q('card-suits', 'Name one of the four suits in a standard French-suited playing-card deck.', list('Hearts|heart;Spades|spade;Diamonds|diamond;Clubs|club')),
    q('short-months', 'Name a Gregorian calendar month with exactly 30 days.', list('April|apr;June|jun;September|sep|sept;November|nov')),
    q('great-lakes', 'Name one of the five North American Great Lakes.', list('Michigan|lake michigan;Superior|lake superior;Erie|lake erie;Ontario|lake ontario;Huron|lake huron')),
    q('noble-gases', 'Name a group 18 element with atomic number below 100. Names or symbols count.', list('Helium|He;Neon|Ne;Argon|Ar;Xenon|Xe;Krypton|Kr;Radon|Rn')),
    q('nato-first', 'Give the NATO phonetic code word for any letter from A through G.', list('Alpha|alfa;Bravo;Charlie;Delta;Echo;Foxtrot;Golf')),
    q('platonic-solids', 'Name one of the five Platonic solids.', list('Cube|hexahedron|regular hexahedron;Tetrahedron|regular tetrahedron;Octahedron|regular octahedron;Dodecahedron|regular dodecahedron;Icosahedron|regular icosahedron')),
  ],
  [
    q('rocky-planets', 'Name a terrestrial (rocky) planet in our solar system.', list('Earth;Mars;Venus;Mercury')),
    q('card-ranks', 'Name a rank in a standard 52-card deck. Jokers do not count.', list('Ace|a;King|k;Queen|q;Jack|j;2|two;10|ten;7|seven;3|three;4|four;5|five;6|six;8|eight;9|nine')),
    q('weekdays', 'Name any day of the seven-day week in English.', list('Monday|mon;Friday|fri;Sunday|sun;Saturday|sat;Tuesday|tue|tues;Wednesday|wed|weds;Thursday|thu|thur|thurs')),
    q('canadian-provinces', 'Name a Canadian province. Territories do not count.', list('Ontario|ON;Quebec|Québec|QC;British Columbia|BC;Alberta|AB;Nova Scotia|NS;Manitoba|MB;Saskatchewan|SK;New Brunswick|NB;Newfoundland and Labrador|NL|newfoundland & labrador;Prince Edward Island|PEI|PE')),
    q('alkali-metals', 'Name a group 1 alkali metal. Hydrogen does not count. Names or symbols count.', list('Sodium|Na;Potassium|K;Lithium|Li;Caesium|cesium|Cs;Rubidium|Rb;Francium|Fr')),
    q('greek-last', 'Name one of the last eight letters of the standard Greek alphabet (rho through omega).', list('Omega|ω;Sigma|σ|ς;Phi|φ;Rho|ρ;Tau|τ;Chi|χ;Psi|ψ;Upsilon|υ')),
    q('polygon-names', 'Give the general side-count name for a polygon with 3 through 10 sides (for example, quadrilateral for 4). Specific subtypes do not count.', list('Triangle|triangles;Quadrilateral|quadrangle|tetragon;Pentagon;Hexagon;Octagon;Heptagon|septagon;Decagon;Nonagon|enneagon')),
  ],
  [
    q('giant-planets', 'Name a gas giant or ice giant in our solar system.', list('Jupiter;Saturn;Neptune;Uranus')),
    q('chess-promotions', 'Name a piece a pawn can promote to in standard chess.', list('Queen;Knight;Rook|castle;Bishop')),
    q('first-half-months', 'Name a month in the first half of the Gregorian year (January through June).', list('January|jan;June|jun;May;March|mar;April|apr;February|feb')),
    q('australian-states', 'Name one of the six Australian states. Territories do not count.', list('New South Wales|NSW;Victoria|VIC;Queensland|QLD;Western Australia|WA;Tasmania|TAS;South Australia|SA')),
    q('halogens', 'Name a group 17 element with atomic number below 100. Names or symbols count.', list('Chlorine|Cl;Fluorine|F;Iodine|I;Bromine|Br;Astatine|At')),
    q('nato-middle', 'Give the NATO phonetic code word for any letter from H through N.', list('Hotel;India;Juliet|juliett;Kilo;Lima;Mike;November')),
    q('roman-symbols', 'Give one of the seven single-letter symbols used in standard Roman numerals.', list('I;V;X;L;C;D;M')),
  ],
  [
    q('galilean-moons', 'Name one of the four Galilean moons of Jupiter.', list('Europa;Io;Ganymede;Callisto')),
    q('dice-faces', 'Give a number on a standard six-sided die. Digits or English words count.', list('6|six;1|one;3|three;2|two;4|four;5|five')),
    q('second-half-months', 'Name a month in the second half of the Gregorian year (July through December).', list('December|dec;July|jul;October|oct;August|aug;September|sep|sept;November|nov')),
    q('uk-countries', 'Name one of the four constituent countries of the United Kingdom.', list('England;Scotland;Wales;Northern Ireland|NI')),
    q('elements-eleven-twenty', 'Name an element with atomic number 11 through 20. Names or symbols count.', list('Calcium|Ca;Sodium|Na;Aluminium|aluminum|Al;Chlorine|Cl;Potassium|K;Silicon|Si;Magnesium|Mg;Sulfur|sulphur|S;Phosphorus|P;Argon|Ar')),
    q('nato-later', 'Give the NATO phonetic code word for any letter from O through U.', list('Oscar;Papa;Quebec|Québec;Romeo;Sierra;Tango;Uniform')),
    q('medium-primes', 'Give a prime number between 20 and 50. Digits or English words count.', list('23|twenty-three|twenty three;29|twenty-nine|twenty nine;31|thirty-one|thirty one;37|thirty-seven|thirty seven;41|forty-one|forty one;43|forty-three|forty three;47|forty-seven|forty seven')),
  ],
  [
    q('planet-names-long', 'Name a solar-system planet whose English name has at least six letters.', list('Jupiter;Saturn;Mercury;Neptune;Uranus')),
    q('tetrominoes', 'Give a letter naming one of the seven standard one-sided tetromino shapes.', list('T|t piece|t-piece;I|i piece|i-piece;O|o piece|o-piece;L|l piece|l-piece;J|j piece|j-piece;S|s piece|s-piece;Z|z piece|z-piece')),
    q('zodiac', 'Name one of the twelve signs of the Western tropical zodiac. Use its conventional English name.', list('Leo;Aries;Gemini;Cancer;Virgo;Libra;Scorpio|scorpius;Taurus;Pisces;Aquarius;Sagittarius;Capricorn|capricornus')),
    q('south-america', 'Name a sovereign country in South America. Overseas territories do not count.', list('Brazil|Brasil;Argentina;Chile;Peru|Perú;Colombia;Venezuela;Ecuador;Uruguay;Paraguay;Bolivia;Guyana;Suriname|Surinam')),
    q('elements-twentyone-thirty', 'Name an element with atomic number 21 through 30. Names or symbols count.', list('Iron|Fe;Copper|Cu;Zinc|Zn;Nickel|Ni;Titanium|Ti;Cobalt|Co;Chromium|Cr;Manganese|Mn;Vanadium|V;Scandium|Sc')),
    q('vowels', 'Give one of the five conventional English vowel letters. Y does not count.', list('A;E;I;O;U')),
    q('square-numbers', 'Give a positive perfect square no greater than 100. Digits or English words count.', list('1|one;4|four;9|nine;16|sixteen;25|twenty-five|twenty five;100|one hundred;36|thirty-six|thirty six;49|forty-nine|forty nine;64|sixty-four|sixty four;81|eighty-one|eighty one')),
  ],
  [
    q('moonwalkers', 'Name an Apollo astronaut who walked on the Moon. Full names or unambiguous surnames count.', list('Neil Armstrong|Armstrong;Buzz Aldrin|Aldrin|Edwin Aldrin|Edwin Buzz Aldrin;Alan Shepard|Shepard;Pete Conrad|Conrad|Charles Conrad;Alan Bean|Bean;Edgar Mitchell|Mitchell|Ed Mitchell;David Scott|Scott|Dave Scott;James Irwin|Irwin|Jim Irwin;John Young|Young;Charles Duke|Duke|Charlie Duke;Eugene Cernan|Cernan|Gene Cernan;Harrison Schmitt|Schmitt|Jack Schmitt')),
    q('rainbow', 'Name one of the seven conventional rainbow colours in ROYGBIV.', list('Red;Blue;Green;Yellow;Orange;Violet;Indigo')),
    q('seasons', 'Name a season in the conventional four-season temperate calendar.', list('Summer;Winter;Spring;Autumn|fall')),
    q('new-england', 'Name one of the six US states in New England. Names or postal abbreviations count.', list('Massachusetts|MA;Maine|ME;Vermont|VT;Connecticut|CT;New Hampshire|NH;Rhode Island|RI')),
    q('single-symbols', 'Name an element whose chemical symbol is a single letter. Names or symbols count.', list('Oxygen|O;Hydrogen|H;Carbon|C;Nitrogen|N;Sulfur|sulphur|S;Potassium|K;Phosphorus|P;Boron|B;Fluorine|F;Iodine|I;Uranium|U;Tungsten|wolfram|W;Vanadium|V;Yttrium|Y')),
    q('greek-middle', 'Name one of letters 9 through 16 of the standard Greek alphabet (iota through pi).', list('Pi|π;Mu|μ;Lambda|λ|lamda;Kappa|κ;Iota|ι;Nu|ν;Xi|ξ;Omicron|ο')),
    q('cube-numbers', 'Give a positive perfect cube no greater than 1000. Use digits.', list('1;8;27;64;125;1000;216;343;512;729')),
  ],
];
mkdirSync(join(root, 'launch-week'), { recursive: true });
weeks.forEach((prompts, i) => {
  const date = `2026-12-${String(16 + i).padStart(2, '0')}`;
  writeFileSync(join(root, 'launch-week', `${date}.json`), JSON.stringify({ schemaVersion:1, id:`launch-${i+1}`, date, prompts }, null, 2) + '\n');
});
console.log(`Wrote ${weeks.length} puzzles and ${weeks.flat().length} prompts.`);
