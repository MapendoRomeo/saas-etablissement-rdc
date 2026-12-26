/** Quoi faire sans téléphone ni code de secours : personne ne reste dehors. */
export function AideCodesPerdus() {
  return (
    <details className="group/aide rounded-xl bg-structure px-4">
      <summary className="flex min-h-11 cursor-pointer items-center text-small font-semibold text-texte-1">
        Je n&apos;ai plus accès à mes codes
      </summary>
      <div className="flex flex-col gap-2 pb-4 text-small text-texte-2">
        <p>
          Cherchez d&apos;abord vos codes de secours : chacun remplace une fois
          votre téléphone. Il en faut un pour vous connecter, un autre pour
          changer de second facteur.
        </p>
        <p>
          S&apos;il n&apos;en reste pas assez, contactez le support de la
          plateforme, ou demandez à votre établissement de le faire. Il vérifie
          votre identité, puis envoie à votre adresse un lien, valable une
          heure, pour activer un nouveau second facteur.
        </p>
      </div>
    </details>
  );
}
