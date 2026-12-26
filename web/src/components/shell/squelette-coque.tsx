/** Coque pendant la lecture de la session : aux dimensions réelles, fixe. */
export function SqueletteCoque() {
  return (
    <div className="flex min-h-dvh bg-toile" role="status" aria-busy="true">
      <span className="sr-only">Ouverture de votre espace…</span>
      <div
        aria-hidden="true"
        className="hidden w-62 shrink-0 flex-col gap-4 px-3 pt-3 lg:flex"
      >
        <div className="h-15 rounded-lg bg-selection-nav" />
        <div className="flex flex-col gap-4 px-3">
          {Array.from({ length: 7 }, (_, index) => (
            <div
              key={index}
              className="h-4 w-32 rounded-full bg-selection-nav/60"
            />
          ))}
        </div>
      </div>
      <div
        aria-hidden="true"
        className="mt-13 flex-1 rounded-t-feuille bg-fond px-4 pt-8 md:px-8 lg:mr-3 lg:mb-3 lg:rounded-b-feuille"
      >
        <div className="h-10 w-64 rounded-full bg-survol" />
        <div className="mt-3 h-4 w-80 max-w-full rounded-full bg-structure" />
      </div>
    </div>
  );
}
