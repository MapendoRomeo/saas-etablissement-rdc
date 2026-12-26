import type { ReactNode } from "react";

/**
 * Écran hors session : le dessin est sur la couverture, le travail sur la
 * feuille. Sur ordinateur, côte à côte ; au téléphone, le dessin devient un
 * bandeau et la feuille monte dessus.
 */
export function CadreFeuille({
  dessin,
  children,
}: {
  dessin: ReactNode;
  children: ReactNode;
}) {
  return (
    <div className="flex min-h-dvh flex-col overflow-x-clip lg:grid lg:grid-cols-[minmax(0,1fr)_minmax(29rem,42%)]">
      <div className="relative h-46 shrink-0 overflow-hidden md:h-72 lg:sticky lg:top-0 lg:h-dvh">
        {dessin}
      </div>
      <main className="relative -mt-6 flex flex-1 animate-page flex-col rounded-t-feuille bg-fond px-5 pt-9 pb-10 md:px-10 md:pt-12 lg:my-3 lg:mr-3 lg:rounded-feuille lg:py-12">
        <div className="mx-auto flex w-full max-w-100 flex-1 flex-col lg:justify-center">
          {children}
        </div>
      </main>
    </div>
  );
}

/** Titre en deux temps : le sujet à l'encre, puis sa précision en gris. */
export function EnteteEtape({
  titre,
  precision,
  children,
}: {
  titre: string;
  precision?: string;
  children?: ReactNode;
}) {
  return (
    <header className="flex flex-col gap-3">
      <div>
        <h1 className="text-heading font-semibold text-balance text-texte-1">
          {titre}
        </h1>
        {precision ? (
          <p className="text-heading font-medium text-balance text-texte-3">
            {precision}
          </p>
        ) : null}
      </div>
      {children ? <p className="text-body text-balance text-texte-2">{children}</p> : null}
    </header>
  );
}
