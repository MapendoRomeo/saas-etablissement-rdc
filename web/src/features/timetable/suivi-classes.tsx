import { CircleAlert, TriangleAlert } from "lucide-react";
import { Avancement, Registre } from "@/components/patterns/avancement";
import { EmptyState } from "@/components/patterns/empty-state";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau, type Colonne } from "@/components/patterns/tableau";
import { Tuile } from "@/components/patterns/tuile";
import { formatDate } from "@/lib/format";
import { compter } from "./signalements";
import type { ClasseSuivie, VueEnsemble } from "./types";
import { heures } from "./volumes";

function Etat({ classe }: { classe: ClasseSuivie }) {
  if (classe.published && classe.draft) {
    return <Statut>Publié, brouillon en cours</Statut>;
  }
  if (classe.published) {
    const { period_name: periode, published_at: date } = classe.published;
    return (
      <Statut>
        {periode ? `${periode}, publié` : "Publié"} le {formatDate(date)}
      </Statut>
    );
  }
  return <Statut>{classe.draft ? "Brouillon" : "À établir"}</Statut>;
}

const conflitsDe = (classe: ClasseSuivie) => classe.draft?.conflict_count ?? 0;

/** À établir, en conflit, ou publiée avec un cours sans enseignant. */
const aReprendre = (classe: ClasseSuivie) =>
  classe.published === null ||
  classe.outdated ||
  conflitsDe(classe) > 0 ||
  (classe.courses_without_teacher ?? 0) > 0;

/** Trois lectures de l'année : ce qui est publié, placé, et à reprendre. */
function Bilan({ classes }: { classes: readonly ClasseSuivie[] }) {
  const publiees = classes.filter((c) => c.published !== null).length;
  const reprises = classes.filter(aReprendre).length;
  // Sans volume prévu, une classe n'a pas de base de comparaison.
  const mesurees = classes.filter(
    (c) => c.expected_hours !== null && c.planned_hours !== null,
  );
  const somme = (cle: "planned_hours" | "expected_hours") =>
    mesurees.reduce((total, c) => total + Number(c[cle]), 0);
  const placees = somme("planned_hours");
  const prevues = somme("expected_hours");
  return (
    <div className="grid gap-3 md:grid-cols-3">
      <Tuile
        aplat="menthe"
        titre="Classes publiées"
        valeur={String(publiees)}
        detail={`sur ${compter(classes.length, "classe", "classes")}`}
      >
        <Registre
          fait={publiees}
          total={classes.length}
          libelle={`${compter(publiees, "classe publiée", "classes publiées")} sur ${classes.length}`}
        />
      </Tuile>
      {prevues > 0 ? (
        <Tuile
          aplat="beurre"
          titre="Heures placées par semaine"
          valeur={heures(String(placees))}
          detail={`sur ${heures(String(prevues))} prévues`}
        >
          <Avancement
            fait={placees}
            total={prevues}
            libelle={`${heures(String(placees))} placées sur ${heures(String(prevues))} prévues`}
            // Haute comme les cases voisines : les trois chiffres s'alignent.
            className="h-3.5"
          />
        </Tuile>
      ) : null}
      <Tuile
        aplat="lilas"
        titre="À reprendre"
        valeur={String(reprises)}
        detail={
          reprises === 0
            ? "Chaque classe est publiée, sans conflit"
            : `${reprises > 1 ? "classes" : "classe"} à établir, en conflit ou sans enseignant`
        }
      >
        {/* Ce qui reste à reprendre est la part hachurée. */}
        <Registre
          fait={classes.length - reprises}
          total={classes.length}
          libelle={`${compter(classes.length - reprises, "classe en ordre", "classes en ordre")} sur ${classes.length}`}
        />
      </Tuile>
    </div>
  );
}

/** Heures placées face aux heures prévues, en clair et en barre. */
function Heures({ classe }: { classe: ClasseSuivie }) {
  const { planned_hours: placees, expected_hours: prevues } = classe;
  return (
    <span className="flex items-center gap-3">
      {placees !== null && prevues !== null && Number(prevues) > 0 ? (
        <Avancement
          fait={Number(placees)}
          total={Number(prevues)}
          libelle="Part des heures placées"
          className="hidden h-2 w-20 text-encre-menthe md:flex xl:w-28"
        />
      ) : null}
      <span className="whitespace-nowrap tabular">
        {heures(placees)}
        {prevues !== null ? (
          <span className="text-texte-3"> sur {heures(prevues)}</span>
        ) : null}
      </span>
    </span>
  );
}

function ATraiter({ classe }: { classe: ClasseSuivie }) {
  const sansEnseignant = classe.courses_without_teacher ?? 0;
  const conflits = conflitsDe(classe);
  if (!conflits && !sansEnseignant && !classe.outdated) {
    // « À établir » se lit déjà dans la colonne voisine.
    return classe.published ? (
      <Statut>
        Rien
        {/* Au téléphone, la colonne n'a plus de titre. */}
        <span className="md:hidden"> à traiter</span>
      </Statut>
    ) : null;
  }
  return (
    <span className="flex flex-col items-start gap-0.5">
      {conflits > 0 ? (
        <Statut ton="danger" icone={CircleAlert}>
          {compter(conflits, "conflit", "conflits")}
        </Statut>
      ) : null}
      {classe.outdated ? (
        <Statut ton="warning" icone={TriangleAlert}>
          Enseignant changé, à republier
        </Statut>
      ) : null}
      {sansEnseignant > 0 ? (
        <Statut ton="warning" icone={TriangleAlert}>
          {compter(sansEnseignant, "cours", "cours")} sans enseignant
        </Statut>
      ) : null}
    </span>
  );
}

/** Où en est chaque classe ; chaque ligne ouvre sa grille. */
export function SuiviClasses({
  ensemble,
  lien,
}: {
  ensemble: VueEnsemble;
  lien: (classe: ClasseSuivie) => string;
}) {
  if (ensemble.classes.length === 0) {
    return (
      <EmptyState
        title={
          ensemble.can_manage
            ? "Aucune classe n'existe pour cette année."
            : "Aucune classe ne vous est rattachée cette année."
        }
        description={
          ensemble.can_manage
            ? "Créez les classes et leurs cours avant d'établir les emplois du temps."
            : undefined
        }
      />
    );
  }
  const nom: Colonne<ClasseSuivie> = {
    cle: "classe",
    titre: "Classe",
    rendu: (c) => c.display_name,
  };
  const etat: Colonne<ClasseSuivie> = {
    cle: "etat",
    titre: "Emploi du temps",
    rendu: (c) => <Etat classe={c} />,
  };
  const gestion: Colonne<ClasseSuivie>[] = [
    {
      cle: "planifie",
      titre: "Heures placées",
      mobile: "valeur",
      rendu: (c) => <Heures classe={c} />,
    },
    {
      cle: "a_traiter",
      titre: "À traiter",
      rendu: (c) => <ATraiter classe={c} />,
    },
  ];
  return (
    <>
      {ensemble.can_manage ? <Bilan classes={ensemble.classes} /> : null}
      <Tableau
        legende="Emplois du temps des classes"
        lignes={ensemble.classes}
        cle={(c) => c.id}
        href={lien}
        colonnes={ensemble.can_manage ? [nom, etat, ...gestion] : [nom, etat]}
      />
    </>
  );
}
