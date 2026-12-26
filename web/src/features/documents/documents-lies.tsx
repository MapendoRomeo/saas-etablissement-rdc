"use client";

import * as React from "react";
import Link from "next/link";
import { FileText, Plus } from "lucide-react";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { LigneListe, ListeGroupee } from "@/components/patterns/liste-groupee";
import { SectionPage } from "@/components/patterns/page";
import { formatTaille } from "@/components/patterns/televersement";
import { Button } from "@/components/ui/button";
import { useLecture, type PageApi } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { usePermissions } from "@/lib/session";
import { ActionsDocument, StatutDocument, TitreDocument } from "./actions";
import { FeuilleDepot } from "./depot";
import { DROIT_DE_JOINDRE, type DocumentRecu, type TypeEntite } from "./types";

const RELECTURE_MS = 5_000;

/** `true` tant qu'un document attend un résultat qui arrivera sans nous. */
export function analyseEnCours(documents: readonly DocumentRecu[]): boolean {
  return documents.some(({ scan }) => scan.state === "pending");
}

/** Documents d'une entité, relus tant qu'une analyse est en cours. */
export function useDocumentsLies(
  type: Exclude<TypeEntite, "school">,
  id: string,
) {
  const { peut, souscrit } = usePermissions();
  const lisible = peut("document.read") && souscrit("documents");
  const [enCours, setEnCours] = React.useState(false);
  const lecture = useLecture<PageApi<DocumentRecu>>(
    lisible ? "/documents" : null,
    {
      parametres: { owner_type: type, owner_id: id, page_size: 100 },
      intervalle: enCours ? RELECTURE_MS : false,
    },
  );
  const attendu = analyseEnCours(lecture.data?.items ?? []);
  if (attendu !== enCours) setEnCours(attendu);
  return { lisible, lecture };
}

/** Une fiche s'arrête à cent documents : elle le dit, et mène à la liste entière. */
function Suite({
  page: { items, total },
  type,
  libelle,
}: {
  page: PageApi<DocumentRecu>;
  type: TypeEntite;
  libelle?: string;
}) {
  if (total <= items.length) return null;
  const recherche = new URLSearchParams({ owner_type: type });
  // La liste cherche une personne par son nom, pas une classe ni un contrat.
  if (libelle && (type === "student" || type === "employee")) {
    recherche.set("q", libelle);
  }
  return (
    <p className="text-small text-texte-2">
      Les {items.length} plus récents sur {total} sont affichés.{" "}
      <Link
        href={`/documents?${recherche}`}
        className="font-medium text-action hover:underline"
      >
        Voir tous les documents
      </Link>
    </p>
  );
}

/**
 * Documents rattachés à un élève, un employé, une classe… avec leur dépôt. À
 * placer dans une fiche ; l'API filtre selon les droits de l'utilisateur.
 *
 * @example
 * <DocumentsLies type="student" id={eleve.id} libelle={eleve.display_name} />
 */
export function DocumentsLies({
  type,
  id,
  libelle,
  titre = "Documents",
  lectureSeule = false,
}: {
  type: Exclude<TypeEntite, "school">;
  id: string;
  /** Nom de l'entité, rappelé dans la feuille de dépôt. */
  libelle?: string;
  titre?: string;
  /** Année clôturée : les pièces se lisent, aucune ne s'ajoute. */
  lectureSeule?: boolean;
}) {
  const { peut } = usePermissions();
  const [depot, setDepot] = React.useState(false);
  const { lisible, lecture } = useDocumentsLies(type, id);

  if (!lisible) return null;
  const agir = DROIT_DE_JOINDRE[type];
  const permis = peut("document.upload") && (!agir || peut(agir));
  const ajouter =
    permis && !lectureSeule ? (
      <Button variant="secondary" onClick={() => setDepot(true)}>
        <Plus aria-hidden="true" className="size-4.5" />
        Ajouter un document
      </Button>
    ) : null;

  return (
    <SectionPage titre={titre} actions={ajouter}>
      <EtatLecture
        lecture={lecture}
        titreErreur="Les documents n'ont pas pu être chargés."
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState icon={FileText} title="Aucun document pour l'instant." />
        }
      >
        {(page) => (
          <>
            <ListeGroupee titre={titre} titreMasque>
              {page.items.map((courant) => (
                <LigneListe
                  key={courant.id}
                  icone={FileText}
                  titre={<TitreDocument document={courant} />}
                  detail={[
                    courant.category_label,
                    formatTaille(courant.size_bytes),
                    formatDate(courant.created_at),
                    courant.access_level === "family"
                      ? type === "class"
                        ? "Partagé avec les familles"
                        : "Partagé avec la famille"
                      : null,
                  ]
                    .filter(Boolean)
                    .join(" · ")}
                  valeur={<StatutDocument document={courant} />}
                  actions={<ActionsDocument document={courant} />}
                />
              ))}
            </ListeGroupee>
            <Suite page={page} type={type} libelle={libelle} />
          </>
        )}
      </EtatLecture>
      <FeuilleDepot
        ouverte={depot}
        surOuverture={setDepot}
        entite={{ type, id, libelle }}
      />
    </SectionPage>
  );
}
