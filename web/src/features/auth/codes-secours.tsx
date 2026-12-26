import { Download } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { Button } from "@/components/ui/button";
import { CLASSES_BOUTON } from "@/features/auth/bouton-etape";

function telechargerCodes(codes: string[], compte: string) {
  try {
    const contenu = [
      `Codes de secours — ${compte}`,
      "Chaque code ne peut être utilisé qu'une seule fois.",
      "",
      ...codes,
      "",
    ].join("\n");
    if (typeof URL.createObjectURL !== "function") return;
    const blob = new Blob([contenu], { type: "text/plain;charset=utf-8" });
    const url = URL.createObjectURL(blob);
    const lien = document.createElement("a");
    lien.href = url;
    lien.download = "codes-secours.txt";
    document.body.appendChild(lien);
    lien.click();
    lien.remove();
    URL.revokeObjectURL(url);
  } catch {
    // Téléchargement indisponible : les codes restent affichés à l'écran.
  }
}

/** Codes de secours, montrés une seule fois : les noter, puis continuer. */
export function CodesSecours({
  codes,
  compte,
  libelleSuite,
  surSuite,
}: {
  codes: string[];
  compte: string;
  libelleSuite: string;
  surSuite: () => void;
}) {
  return (
    <>
      <Alerte
        ton="attention"
        titre="Ces codes ne seront plus affichés après avoir quitté cet écran."
      >
        Chaque code ne peut être utilisé qu&apos;une seule fois.
      </Alerte>

      <ul
        aria-label="Codes de secours"
        className="grid grid-cols-1 gap-x-6 gap-y-2 rounded-xl bg-beurre p-5 text-encre-beurre sm:grid-cols-2"
      >
        {codes.map((valeur) => (
          <li key={valeur}>
            <code className="font-mono text-body font-semibold">{valeur}</code>
          </li>
        ))}
      </ul>

      <div className="flex flex-col gap-3">
        <Button className={CLASSES_BOUTON} onClick={surSuite}>
          {libelleSuite}
        </Button>
        <Button
          variant="secondary"
          className={CLASSES_BOUTON}
          onClick={() => telechargerCodes(codes, compte)}
        >
          <Download aria-hidden="true" className="size-5" />
          Télécharger les codes de secours
        </Button>
      </div>
    </>
  );
}
