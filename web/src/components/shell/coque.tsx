"use client";

/**
 * Coque de l'application connectée (US-19-02, US-19-03, US-19-05). Elle fournit
 * session, année scolaire et requêtes aux écrans, qui ne sont rendus qu'une
 * fois l'utilisateur connu.
 */

import * as React from "react";
import { usePathname, useRouter } from "next/navigation";
import { QueryClientProvider } from "@tanstack/react-query";
import { AccesRefuse } from "@/components/shell/acces-refuse";
import { Bandeaux } from "@/components/shell/bandeaux";
import { ContenuBarreLaterale } from "@/components/shell/barre-laterale";
import { BarreOutils } from "@/components/shell/barre-outils";
import { FournisseurEntete } from "@/components/shell/entete-contexte";
import { SqueletteCoque } from "@/components/shell/squelette-coque";
import { SheetNavigation } from "@/components/shell/navigation-mobile";
import { Toaster } from "@/components/ui/sonner";
import { creerClientRequetes } from "@/lib/api/requetes";
import { cahierDe, pageAccueil, refusAcces } from "@/lib/navigation/plan";
import { FournisseurAnnee } from "@/lib/session/annee";
import { FournisseurSession, useSession } from "@/lib/session/session";
import { cn } from "@/lib/utils";

const CLE_BARRE = "barre-laterale";

export function Coque({ children }: { children: React.ReactNode }) {
  const [client] = React.useState(creerClientRequetes);
  return (
    <QueryClientProvider client={client}>
      <FournisseurSession chargement={<SqueletteCoque />}>
        <FournisseurAnnee>
          <FournisseurEntete>
            <Structure>{children}</Structure>
          </FournisseurEntete>
        </FournisseurAnnee>
      </FournisseurSession>
      <Toaster />
    </QueryClientProvider>
  );
}

function lireBarreVisible(): boolean {
  try {
    return window.localStorage.getItem(CLE_BARRE) !== "masquee";
  } catch {
    return true;
  }
}

/** Structure visuelle ; exige session, année et en-tête. */
export function Structure({ children }: { children: React.ReactNode }) {
  const chemin = usePathname();
  const session = useSession();
  const router = useRouter();
  const accueil = pageAccueil(session);
  // La connexion mène à `/espace` ; une famille a son propre accueil.
  const autreAccueil = chemin === "/espace" && accueil !== chemin;
  React.useEffect(() => {
    if (autreAccueil) router.replace(accueil);
  }, [autreAccueil, accueil, router]);
  const refus = refusAcces(chemin, session);
  // Sur la racine : les panneaux, rendus hors de la coque, suivent aussi.
  const cahier = cahierDe(chemin);
  React.useLayoutEffect(() => {
    const racine = document.documentElement;
    racine.dataset.cahier = cahier;
    return () => {
      delete racine.dataset.cahier;
    };
  }, [cahier]);
  const [menuOuvert, setMenuOuvert] = React.useState(false);
  // Rendu après la session, donc jamais côté serveur : lecture directe.
  const [barreVisible, setBarreVisible] = React.useState(lireBarreVisible);

  function basculerBarre() {
    const visible = !barreVisible;
    setBarreVisible(visible);
    try {
      window.localStorage.setItem(CLE_BARRE, visible ? "visible" : "masquee");
    } catch {
      // Stockage indisponible : le choix vaut pour cette page seulement.
    }
  }

  return (
    <div className="flex min-h-dvh bg-toile">
      <a
        href="#contenu"
        data-coque="evitement"
        className="fixed top-2 left-2 z-50 -translate-y-20 rounded-full bg-bouton px-4 py-2 text-small font-medium text-sur-bouton focus-visible:translate-y-0"
      >
        Aller au contenu
      </a>
      {barreVisible ? (
        <aside
          data-coque="laterale"
          className="sticky top-0 hidden h-dvh w-62 shrink-0 flex-col lg:flex"
        >
          <ContenuBarreLaterale />
        </aside>
      ) : null}
      <SheetNavigation ouverte={menuOuvert} surChangement={setMenuOuvert} />

      <div
        className={cn(
          "flex min-w-0 flex-1 flex-col lg:pr-3 lg:pb-3",
          !barreVisible && "lg:pl-3",
        )}
      >
        <BarreOutils
          surOuvertureMenu={() => setMenuOuvert(true)}
          barreVisible={barreVisible}
          surBasculeBarre={basculerBarre}
        />
        <div
          data-coque="feuille"
          className="relative flex flex-1 flex-col rounded-t-feuille bg-fond lg:rounded-b-feuille"
        >
          <CoinsFeuille />
          <Bandeaux />
          <main id="contenu" tabIndex={-1} className="flex-1 outline-none">
            {autreAccueil ? null : refus ? (
              <AccesRefuse motif={refus} />
            ) : (
              // Next garde en mémoire les écrans quittés (`cacheComponents`) :
              // sans cette clé, un encaissement rouvert reprendrait l'élève et le
              // montant du payeur précédent, et un dialogue resterait ouvert. Ce
              // qui doit survivre vit dans l'URL et le cache des lectures.
              <div key={chemin} className="animate-page">
                {children}
              </div>
            )}
          </main>
        </div>
      </div>
    </div>
  );
}

/**
 * Coins hauts de la feuille, collés sous la barre d'outils : le contenu qui
 * défile reste dans une feuille aux bords arrondis.
 */
function CoinsFeuille() {
  const coin = "absolute top-0 size-(--rayon-feuille) print:hidden";
  return (
    <div
      aria-hidden="true"
      className="pointer-events-none sticky top-13 z-20 h-0"
    >
      <span
        className={cn(
          coin,
          "left-0 bg-[radial-gradient(circle_at_100%_100%,transparent_calc(var(--rayon-feuille)-0.5px),var(--toile)_var(--rayon-feuille))]",
        )}
      />
      <span
        className={cn(
          coin,
          "right-0 bg-[radial-gradient(circle_at_0%_100%,transparent_calc(var(--rayon-feuille)-0.5px),var(--toile)_var(--rayon-feuille))]",
        )}
      />
    </div>
  );
}
