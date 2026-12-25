import type { Aplat } from "@/components/patterns/aplats";
import { cn } from "@/lib/utils";

/**
 * Dessins d'objets d'école des écrans hors session. Aplats sans dégradé ni
 * contour, tous tirés des tokens : ils suivent donc le mode sombre. Purement
 * décoratifs, cachés aux lecteurs d'écran.
 */

type Teinte = Exclude<Aplat, "sauge" | "brume">;

const TEINTES: Record<Teinte, { fond: string; voile: string; trait: string }> = {
  menthe: {
    fond: "fill-menthe",
    voile: "fill-encre-menthe/15",
    trait: "stroke-encre-menthe/50",
  },
  ciel: {
    fond: "fill-ciel",
    voile: "fill-encre-ciel/15",
    trait: "stroke-encre-ciel/50",
  },
  lilas: {
    fond: "fill-lilas",
    voile: "fill-encre-lilas/15",
    trait: "stroke-encre-lilas/50",
  },
  rose: {
    fond: "fill-rose",
    voile: "fill-encre-rose/15",
    trait: "stroke-encre-rose/50",
  },
  beurre: {
    fond: "fill-beurre",
    voile: "fill-encre-beurre/15",
    trait: "stroke-encre-beurre/50",
  },
  peche: {
    fond: "fill-peche",
    voile: "fill-encre-peche/15",
    trait: "stroke-encre-peche/50",
  },
};

/** Ombre à plat : la même forme, décalée. Le voile reste sombre dans les deux
 * thèmes ; une encre, elle, éclairerait la couverture en mode sombre. */
const OMBRE = "fill-voile/30";

const arrondi = (valeur: number) => Math.round(valeur * 10) / 10;

type Cadre = { x: number; y: number; l: number; h: number };

/** Intervalle entre deux lignes fortes ; une réglure en compte trois fines. */
const INTERLIGNE = 36;

/** Papier Seyès : lignes fines, une forte sur quatre, marge à gauche. */
function Seyes({ x, y, l, h, marge }: Cadre & { marge?: number }) {
  let fines = "";
  let fortes = "";
  for (let dy = INTERLIGNE / 4, rang = 1; dy < h - 2; dy += INTERLIGNE / 4, rang += 1) {
    const ligne = `M${x} ${y + dy}h${l}`;
    if (rang % 4 === 0) fortes += ligne;
    else fines += ligne;
  }
  for (let dx = INTERLIGNE; dx < l - 2; dx += INTERLIGNE) fortes += `M${x + dx} ${y}v${h}`;
  return (
    <>
      <path d={fines} className="stroke-separateur/60" strokeWidth={1} />
      <path d={fortes} className="stroke-separateur" strokeWidth={1.6} />
      {marge ? (
        <path
          d={`M${x + marge} ${y}v${h}`}
          className="stroke-encre-rose/45"
          strokeWidth={2.4}
        />
      ) : null}
    </>
  );
}

/** Rangée de boucles, l'exercice des premières pages d'écriture. */
function tracerBoucles(nombre: number, pas = 32, largeur = 12, hauteur = 18): string {
  const avance = pas / (2 * Math.PI);
  const point = (t: number) => [
    avance * t + largeur * Math.sin(t),
    hauteur * Math.cos(t) - hauteur,
  ];
  const pente = (t: number) => [
    avance + largeur * Math.cos(t),
    -hauteur * Math.sin(t),
  ];
  const quart = Math.PI / 2;
  let trace = "M0 0";
  for (let i = 0; i < nombre * 4; i += 1) {
    const [x0, y0] = point(i * quart);
    const [x1, y1] = point((i + 1) * quart);
    const [px0, py0] = pente(i * quart);
    const [px1, py1] = pente((i + 1) * quart);
    trace += `C${[
      x0! + (px0! * quart) / 3,
      y0! + (py0! * quart) / 3,
      x1! - (px1! * quart) / 3,
      y1! - (py1! * quart) / 3,
      x1!,
      y1!,
    ]
      .map(arrondi)
      .join(" ")}`;
  }
  return trace;
}

function Boucles({
  x,
  y,
  nombre,
  className,
}: {
  x: number;
  y: number;
  nombre: number;
  className?: string;
}) {
  return (
    <path
      transform={`translate(${x} ${y}) skewX(-12)`}
      d={tracerBoucles(nombre)}
      pathLength={1}
      strokeDasharray={1}
      strokeWidth={5}
      strokeLinecap="round"
      className={cn("stroke-action", className)}
    />
  );
}

/** Cahier fermé sous son protège-cahier : dos, étiquette, rien d'écrit. */
function Cahier({
  x,
  y,
  l,
  h,
  teinte,
  etiquette = 60,
}: Cadre & { teinte: Teinte; etiquette?: number }) {
  const { fond, voile, trait } = TEINTES[teinte];
  const gauche = 84;
  const large = l - gauche - 40;
  return (
    <g transform={`translate(${x} ${y})`}>
      <rect x={10} y={13} width={l} height={h} rx={22} className={OMBRE} />
      <rect width={l} height={h} rx={22} className={fond} />
      <path
        d={`M22 0H46V${h}H22A22 22 0 0 1 0 ${h - 22}V22A22 22 0 0 1 22 0Z`}
        className={voile}
      />
      <rect x={gauche} y={etiquette} width={large} height={112} rx={14} className="fill-fond" />
      <path
        d={`M${gauche + 24} ${etiquette + 40}h${large - 48}M${gauche + 24} ${etiquette + 74}h${Math.round(large * 0.42)}`}
        className={trait}
        strokeWidth={6}
        strokeLinecap="round"
      />
    </g>
  );
}

/** Règle transparente, graduée tous les millimètres du papier. */
function Regle({ x, y, l, h }: Cadre) {
  let petites = "";
  let grandes = "";
  const chiffres: { valeur: number; position: number }[] = [];
  for (let rang = 0, dy = 28; dy < h - 24; rang += 1, dy += 9) {
    if (rang % 10 === 0) {
      grandes += `M0 ${dy}h30`;
      chiffres.push({ valeur: rang / 10, position: dy });
    } else {
      petites += `M0 ${dy}h${rang % 5 === 0 ? 22 : 13}`;
    }
  }
  return (
    <g transform={`translate(${x} ${y})`}>
      <rect x={10} y={13} width={l} height={h} rx={14} className={OMBRE} />
      <rect width={l} height={h} rx={14} className="fill-fond/65" />
      <path d={petites} className="stroke-encre-sarcelle/60" strokeWidth={2} />
      <path d={grandes} className="stroke-encre-sarcelle" strokeWidth={2.6} />
      {chiffres.map(({ valeur, position }) => (
        <text
          key={valeur}
          transform={`translate(38 ${position}) rotate(90)`}
          textAnchor="middle"
          className="fill-encre-sarcelle font-sans font-semibold"
          fontSize={19}
        >
          {valeur}
        </text>
      ))}
    </g>
  );
}

const CORPS_CRAYON = "M56 -20Q67 -13.4 56 -6.7Q67 0 56 6.7Q67 13.4 56 20H";

/** Crayon couché, la pointe à l'origine du repère. */
function Crayon({
  x,
  y,
  angle,
  longueur = 440,
  casse = false,
}: {
  x: number;
  y: number;
  angle: number;
  longueur?: number;
  casse?: boolean;
}) {
  const virole = longueur - 62;
  return (
    <g transform={`translate(${x} ${y}) rotate(${angle})`}>
      <path
        d={`${casse ? "M22 -7L56 -20" : "M0 0L56 -20"}H${longueur - 14}Q${longueur} -20 ${longueur} -6V6Q${longueur} 20 ${longueur - 14} 20H56L${casse ? "22 7" : "0 0"}Z`}
        transform={`rotate(${-angle}) translate(9 14) rotate(${angle})`}
        className={OMBRE}
      />
      <path
        d={casse ? "M22 -7.9L68 -24V24L22 7.9L30 3L24 -2Z" : "M0 0L68 -24V24Z"}
        className="fill-peche"
      />
      {casse ? null : <path d="M0 0L19 -6.8V6.8Z" className="fill-action" />}
      <path d={`${CORPS_CRAYON}${virole}V-20Z`} className="fill-bouton" />
      <path d={`M56 -20Q67 -13.4 56 -6.7H${virole}V-20Z`} className="fill-sur-bouton/20" />
      <path d={`M56 6.7Q67 13.4 56 20H${virole}V6.7Z`} className="fill-voile" />
      <path d={`M${virole} -20h28v40h-28Z`} className="fill-brume" />
      <path
        d={`M${virole + 9} -20v40M${virole + 19} -20v40`}
        className="stroke-encre-brume/40"
        strokeWidth={3}
      />
      <path
        d={`M${virole + 28} -20H${longueur - 14}Q${longueur} -20 ${longueur} -6V6Q${longueur} 20 ${longueur - 14} 20H${virole + 28}Z`}
        className="fill-rose"
      />
    </g>
  );
}

/** Bâton de craie, le bout usé un peu plus soutenu. */
function Craie({
  x,
  y,
  l = 190,
  fond,
  voile = "fill-encre-sarcelle/12",
}: {
  x: number;
  y: number;
  l?: number;
  fond: string;
  voile?: string;
}) {
  return (
    <g transform={`translate(${x} ${y})`}>
      <rect x={8} y={11} width={l} height={40} rx={13} className={OMBRE} />
      <rect width={l} height={40} rx={13} className={fond} />
      <path d={`M${l - 30} 0h17a13 13 0 0 1 13 13v14a13 13 0 0 1 -13 13h-17Z`} className={voile} />
    </g>
  );
}

const CLASSES_DESSIN = "pointer-events-none fill-none select-none";

/**
 * Un bureau vu d'en haut, tout rangé d'équerre ; seul le crayon est de travers,
 * au bout de la ligne qu'il écrit. Le centre reste lisible quelle que soit la
 * découpe : grande colonne sur ordinateur, bandeau au téléphone.
 */
export function DessinBureau({ className }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 1000 1000"
      preserveAspectRatio="xMidYMid slice"
      aria-hidden="true"
      focusable="false"
      className={cn(CLASSES_DESSIN, className)}
    >
      <g transform="rotate(-9 500 500)">
        <Cahier x={-46} y={74} l={296} h={384} teinte="beurre" />
        <Cahier x={-46} y={492} l={296} h={384} teinte="rose" />
        <Cahier x={-46} y={910} l={296} h={384} teinte="ciel" />
        <Cahier x={284} y={-176} l={422} h={392} teinte="ciel" etiquette={196} />
        <Cahier x={284} y={838} l={422} h={392} teinte="menthe" etiquette={52} />
        <Cahier x={846} y={64} l={296} h={384} teinte="lilas" />
        <Craie x={846} y={490} fond="fill-fond" />
        <Craie x={846} y={552} l={150} fond="fill-beurre" voile="fill-encre-beurre/15" />
        <Craie x={846} y={614} l={204} fond="fill-rose" voile="fill-encre-rose/15" />
        {/* Étiquette basse : plus haut, son blanc mange le coin de la feuille au téléphone. */}
        <Cahier x={846} y={694} l={296} h={384} teinte="beurre" etiquette={212} />

        <rect x={294} y={263} width={422} height={542} rx={10} className={OMBRE} />
        <rect x={284} y={250} width={422} height={542} rx={10} className="fill-fond" />
        <Seyes x={284} y={250} l={422} h={542} marge={72} />
        <Boucles
          x={374}
          y={394}
          nombre={9}
          className="animate-coche [animation-delay:300ms] [animation-duration:700ms]"
        />
        <Boucles
          x={374}
          y={466}
          nombre={5}
          className="animate-coche [animation-delay:950ms] [animation-duration:500ms]"
        />

        <Regle x={742} y={-40} l={72} h={1080} />
        <Crayon x={545} y={462} angle={-47} />
      </g>
    </svg>
  );
}

/** Bord d'une feuille arrachée, de haut en bas. */
function dechirure(x: number, y: number, h: number): string {
  const dents = [0, 13, 4, 20, 9, 16, 2, 14, 6, 22, 10, 3, 17, 7, 19, 5];
  const pas = h / dents.length;
  return dents
    .map((dent, rang) => `L${x + dent} ${arrondi(y + pas * (rang + 0.5))}`)
    .join("");
}

/**
 * Page introuvable : un cahier ouvert à la page 403, la 404 arrachée, la 405
 * dessous. Ce qui manque est hachuré, comme partout dans l'application.
 */
export function DessinPageArrachee({ className }: { className?: string }) {
  let hachures = "";
  for (let d = -560; d < 340; d += 15) hachures += `M${d} 560L${d + 560} 0`;
  return (
    <svg
      viewBox="0 0 1000 1000"
      preserveAspectRatio="xMidYMid slice"
      aria-hidden="true"
      focusable="false"
      className={cn(CLASSES_DESSIN, className)}
    >
      <defs>
        <clipPath id="page-manquante">
          <rect width={336} height={560} rx={8} />
        </clipPath>
      </defs>
      <g transform="rotate(-9 500 500)">
        <Cahier x={60} y={-250} l={300} h={390} teinte="beurre" />
        <Craie x={420} y={76} fond="fill-fond" />
        <Craie x={640} y={76} l={150} fond="fill-lilas" voile="fill-encre-lilas/15" />
        <Cahier x={640} y={870} l={300} h={390} teinte="lilas" etiquette={40} />

        <rect x={138} y={193} width={736} height={620} rx={26} className={OMBRE} />
        <rect x={128} y={180} width={736} height={620} rx={26} className="fill-rose" />
        <path d="M480 180h32v620h-32Z" className="fill-encre-rose/15" />

        <rect x={156} y={210} width={336} height={560} rx={8} className="fill-fond" />
        <Seyes x={156} y={210} l={336} h={560} marge={72} />
        <text x={178} y={752} fontSize={24} className="tabular fill-texte-3 font-sans font-semibold">
          403
        </text>

        <g transform="translate(500 210)">
          <rect width={336} height={560} rx={8} className="fill-fond" />
          <g clipPath="url(#page-manquante)">
            <path d={hachures} className="stroke-encre-rose/35" strokeWidth={3} />
          </g>
          <rect x={262} y={518} width={64} height={34} rx={17} className="fill-fond" />
          <text
            x={294}
            y={543}
            fontSize={24}
            textAnchor="middle"
            className="tabular fill-texte-3 font-sans font-semibold"
          >
            405
          </text>
        </g>
        <path d={`M500 210${dechirure(530, 210, 560)}L500 770Z`} transform="translate(6 8)" className={OMBRE} />
        <path d={`M500 210H544${dechirure(530, 210, 560)}L538 770H500Z`} className="fill-fond" />
        <Boucles
          x={244}
          y={354}
          nombre={6}
          className="animate-coche [animation-delay:250ms] [animation-duration:600ms]"
        />
        <Crayon x={650} y={660} angle={-31} longueur={400} />
      </g>
    </svg>
  );
}

/** Panne : la mine s'est cassée au milieu de la ligne. */
export function DessinMineCassee({ className }: { className?: string }) {
  return (
    <svg
      viewBox="0 0 1000 1000"
      preserveAspectRatio="xMidYMid slice"
      aria-hidden="true"
      focusable="false"
      className={cn(CLASSES_DESSIN, className)}
    >
      <g transform="rotate(-9 500 500)">
        <Cahier x={-60} y={250} l={290} h={390} teinte="lilas" />
        <Cahier x={-60} y={680} l={290} h={390} teinte="menthe" />
        <Cahier x={790} y={330} l={290} h={390} teinte="beurre" />
        <Craie x={790} y={250} fond="fill-fond" />
        <rect x={278} y={213} width={478} height={700} rx={10} className={OMBRE} />
        <rect x={268} y={200} width={478} height={700} rx={10} className="fill-fond" />
        <Seyes x={268} y={200} l={478} h={700} marge={72} />
        <Boucles
          x={358}
          y={416}
          nombre={5}
          className="animate-coche [animation-delay:250ms] [animation-duration:600ms]"
        />
        <path
          d="M521 416l13 -24 9 33 13 -21 12 15"
          strokeWidth={5}
          strokeLinecap="round"
          strokeLinejoin="round"
          className="stroke-action"
        />
        <path d="M584 424l20 -9 -2 15Z" className="fill-action" />
        <Crayon x={612} y={444} angle={-42} casse />
      </g>
    </svg>
  );
}

/** Cahier miniature : un établissement, sa couleur. */
export function MiniCahier({ teinte }: { teinte: Aplat }) {
  const { fond, voile } = MINIATURES[teinte];
  return (
    <svg
      viewBox="0 0 44 54"
      aria-hidden="true"
      focusable="false"
      className={cn(CLASSES_DESSIN, "h-13.5 w-11 shrink-0")}
    >
      <rect width={44} height={54} rx={9} className={fond} />
      <path d="M9 0h3v54H9a9 9 0 0 1 -9 -9V9a9 9 0 0 1 9 -9Z" className={voile} />
      <rect x={18} y={11} width={19} height={14} rx={4} className="fill-fond" />
    </svg>
  );
}

const MINIATURES: Record<Aplat, { fond: string; voile: string }> = {
  ...TEINTES,
  sauge: { fond: "fill-sauge", voile: "fill-encre-sauge/25" },
  brume: { fond: "fill-brume", voile: "fill-encre-brume/25" },
};
