"use client";

/**
 * Emploi du temps (US-09-02, US-09-03) : avancement des classes, puis semaine
 * d'une classe, d'un enseignant ou d'une salle. La vue est dans l'URL.
 */

import * as React from "react";
import Link from "next/link";
import { useSearchParams } from "next/navigation";
import { CalendarDays } from "lucide-react";
import { ChoixSegmente } from "@/components/patterns/choix-segmente";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SelecteurRecherche } from "@/components/patterns/selecteur-recherche";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Button } from "@/components/ui/button";
import { useLecture } from "@/lib/api/requetes";
import { accesAutorise } from "@/lib/navigation/plan";
import { remplacerParametres } from "@/lib/navigation/url";
import { useAnnee, usePermissions, useSession } from "@/lib/session";
import { SuiviClasses } from "./suivi-classes";
import type { VueEnsemble } from "./types";
import { LIEN_PAGE, VueDeClasse } from "./vue-classe";
import { VueDeRessource } from "./vue-ressource";

type Vue = "moi" | "classe" | "enseignant" | "salle";

/** Sans cours choisi, l'enseignant y trouve la liste des siens (UX-ASM-04). */
const LIEN_CARNET = "/enseignement/carnet";

const LIBELLES: Record<Vue, string> = {
  moi: "Mes cours",
  classe: "Classes",
  enseignant: "Enseignants",
  salle: "Salles",
};

const INVITES: Record<Exclude<Vue, "moi">, string> = {
  classe: "Choisir une classe",
  enseignant: "Choisir un enseignant",
  salle: "Choisir une salle",
};

type Ressource = { id: string; nom: string };

function lienVers(vue: Vue, id?: string): string {
  const parametres = new URLSearchParams({ vue });
  if (id) parametres.set("id", id);
  // L'année choisie doit survivre au changement de vue.
  const annee =
    typeof window === "undefined"
      ? null
      : new URLSearchParams(window.location.search).get("annee");
  if (annee) parametres.set("annee", annee);
  return `${LIEN_PAGE}?${parametres}`;
}

/** Tout l'écran se lit dans l'adresse : en changer n'interroge pas le serveur. */
function allerVers(vue: Vue, id?: string) {
  window.history.pushState(null, "", lienVers(vue, id));
}

function Contenu({ ensemble }: { ensemble: VueEnsemble }) {
  const recherche = useSearchParams();
  const session = useSession();
  const enseigne = session.profiles.teacher_id !== null;
  const vues: Vue[] = [
    ...(enseigne ? (["moi"] as const) : []),
    "classe",
    ...(ensemble.teachers.length > 0 ? (["enseignant"] as const) : []),
    ...(ensemble.rooms.length > 0 ? (["salle"] as const) : []),
  ];
  const demandee = vues.find((v) => v === recherche.get("vue"));
  const vue: Vue =
    demandee ?? (enseigne && !ensemble.can_manage ? "moi" : "classe");
  const id = recherche.get("id");
  const edition = recherche.get("mode") === "brouillon";

  const ressources: Record<Exclude<Vue, "moi">, Ressource[]> = {
    classe: ensemble.classes.map((c) => ({ id: c.id, nom: c.display_name })),
    enseignant: ensemble.teachers.map((t) => ({
      id: t.id,
      nom: t.display_name,
    })),
    salle: ensemble.rooms.map((s) => ({ id: s.id, nom: s.name })),
  };
  const choisie =
    vue === "moi" ? null : (ressources[vue].find((r) => r.id === id) ?? null);

  const selecteur = (
    <div className="sans-impression flex flex-wrap items-center gap-x-4 gap-y-3">
      {vues.length > 1 ? (
        <ChoixSegmente
          libelle="Vue"
          segments={vues.map((v) => ({ valeur: v, libelle: LIBELLES[v] }))}
          valeur={vue}
          surChangement={(v) => allerVers(v as Vue)}
        />
      ) : null}
      {vue !== "moi" && (vue !== "classe" || id) ? (
        <SelecteurRecherche<Ressource>
          options={ressources[vue]}
          cleDe={(r) => r.id}
          libelleDe={(r) => r.nom}
          valeur={choisie}
          surChangement={(r) => allerVers(vue, r?.id)}
          invite={INVITES[vue]}
          aria-label={INVITES[vue]}
          className="w-full md:w-70"
        />
      ) : null}
      {vue === "moi" && accesAutorise(LIEN_CARNET, session) ? (
        <Button asChild variant="secondary">
          <Link href={LIEN_CARNET}>Carnets de notes</Link>
        </Button>
      ) : null}
    </div>
  );

  if (vue === "moi") {
    return (
      <VueDeRessource
        chemin="/timetable/me"
        annee={ensemble.academic_year.id}
        angle="enseignant"
        titre="Mes cours"
        parent={null}
        vide="Aucun de vos cours n'est encore publié pour cette année."
        selecteur={selecteur}
        prochain
      />
    );
  }
  if (vue === "classe" && id) {
    return (
      <VueDeClasse
        key={id}
        id={id}
        periode={recherche.get("periode")}
        surPeriode={(periode) => remplacerParametres({ periode })}
        edition={edition}
        surEdition={(active) =>
          remplacerParametres({ mode: active ? "brouillon" : null })
        }
        selecteur={selecteur}
      />
    );
  }
  if (vue !== "classe" && id) {
    const enseignant = vue === "enseignant";
    return (
      <VueDeRessource
        key={id}
        chemin={
          enseignant ? `/timetable/teachers/${id}` : `/timetable/rooms/${id}/week`
        }
        annee={ensemble.academic_year.id}
        angle={vue}
        titre={choisie?.nom ?? LIBELLES[vue]}
        parent={{ href: lienVers(vue), libelle: "Emploi du temps" }}
        vide={
          enseignant
            ? "Aucun cours publié pour cet enseignant cette année."
            : "Aucun cours publié dans cette salle cette année."
        }
        selecteur={selecteur}
      />
    );
  }
  return (
    <>
      <EntetePage
        titre="Emploi du temps"
        precision={ensemble.academic_year.name}
        parent={null}
      />
      {selecteur}
      {vue === "classe" ? (
        <SuiviClasses
          ensemble={ensemble}
          lien={(classe) => lienVers("classe", classe.id)}
        />
      ) : (
        <EmptyState
          title={`${INVITES[vue]} pour voir sa semaine.`}
          description="Seuls les emplois du temps publiés apparaissent ici."
        />
      )}
    </>
  );
}

export function EcranEmploiDuTemps() {
  const { annee } = useAnnee();
  const { peut } = usePermissions();
  const lecture = useLecture<VueEnsemble>(
    annee ? "/timetable/overview" : null,
    { parametres: { year_id: annee?.id } },
  );
  if (!annee) {
    return (
      <CorpsPage>
        <EntetePage titre="Emploi du temps" />
        <EmptyState
          icon={CalendarDays}
          title="Aucune année scolaire n'est active."
          description="Un emploi du temps se rattache à une année."
          action={
            peut("academic.year.manage") ? (
              <Button asChild>
                <Link href="/configuration/annees">
                  Ouvrir les années scolaires
                </Link>
              </Button>
            ) : undefined
          }
        />
      </CorpsPage>
    );
  }
  return (
    <CorpsPage>
      {lecture.data === undefined ? (
        <EntetePage titre="Emploi du temps" parent={null} />
      ) : null}
      <EtatLecture
        lecture={lecture}
        titreErreur="Les emplois du temps n'ont pas pu être chargés."
        chargement={
          <SkeletonTable rows={8} label="Chargement des emplois du temps…" />
        }
      >
        {(ensemble) => <Contenu ensemble={ensemble} />}
      </EtatLecture>
    </CorpsPage>
  );
}
