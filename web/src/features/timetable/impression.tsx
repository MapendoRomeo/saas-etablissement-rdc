import { useSession } from "@/lib/session";

/**
 * Feuille A4 paysage : l'en-tête remplace celui de l'écran, la grille occupe la
 * largeur. Le style est posé avec la grille, donc sur ses seuls écrans.
 */
const STYLE_FEUILLE = `@media print {
  @page { size: A4 landscape; margin: 10mm; }
  [data-slot="corps-page"] > header { display: none; }
  [data-slot="corps-page"] { gap: 4mm; }
}`;

export function FeuilleImprimee({
  titre,
  mention,
}: {
  /** « 1re Électronique A » */
  titre: string;
  /** Année, version, date de publication. */
  mention: string;
}) {
  const { tenant } = useSession();
  return (
    <>
      <style>{STYLE_FEUILLE}</style>
      <div className="hidden items-end justify-between border-b border-separateur pb-2 print:flex">
        <div>
          <p className="text-small">{tenant.name}</p>
          <p className="text-title font-semibold">
            Emploi du temps · {titre}
          </p>
        </div>
        <p className="text-caption">{mention}</p>
      </div>
    </>
  );
}
