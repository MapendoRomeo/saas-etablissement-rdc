"use client";

import * as React from "react";
import Link from "next/link";
import { FileText, Plus } from "lucide-react";
import { Alerte } from "@/components/patterns/alerte";
import { EmptyState } from "@/components/patterns/empty-state";
import { TableauListe, useListe } from "@/components/patterns/liste";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { formatTaille } from "@/components/patterns/televersement";
import { Button } from "@/components/ui/button";
import { useLecture } from "@/lib/api/requetes";
import { formatDate } from "@/lib/format";
import { accesAutorise } from "@/lib/navigation/plan";
import { usePermissions, useSession } from "@/lib/session";
import { ActionsDocument, StatutDocument, TitreDocument } from "./actions";
import { FeuilleDepot } from "./depot";
import { analyseEnCours } from "./documents-lies";
import {
  LIBELLES_ENTITES,
  libelleAcces,
  pageEntite,
  type DocumentRecu,
  type ReglagesDocuments,
} from "./types";

const RELECTURE_MS = 5_000;

/** L'entité liée ; un lien si l'utilisateur peut ouvrir sa page. */
function Rattachement({ owner }: { owner: DocumentRecu["owner"] }) {
  const session = useSession();
  const libelle = owner.label ?? LIBELLES_ENTITES[owner.type];
  const page = pageEntite(owner);
  if (!page || !accesAutorise(page.split("?")[0]!, session)) return libelle;
  return (
    <Link href={page} className="text-action hover:underline">
      {libelle}
    </Link>
  );
}

/** Documents accessibles à l'utilisateur, toutes entités confondues. */
export function EcranDocuments() {
  const { peut } = usePermissions();
  const equipe = peut("document.upload");
  const [depot, setDepot] = React.useState(false);
  const reglages = useLecture<ReglagesDocuments>("/documents/settings", {
    fraicheur: 5 * 60_000,
  });
  const liste = useListe<DocumentRecu>("/documents", {
    filtres: ["owner_type", "category", "status"],
  });

  // Suit l'analyse des dépôts récents, puis s'arrête.
  const attendu = analyseEnCours(liste.lecture.data?.items ?? []);
  const { refetch } = liste.lecture;
  React.useEffect(() => {
    if (!attendu) return;
    const minuterie = setInterval(() => {
      if (document.visibilityState === "visible") void refetch();
    }, RELECTURE_MS);
    return () => clearInterval(minuterie);
  }, [attendu, refetch]);

  const ajouter = equipe ? (
    <Button onClick={() => setDepot(true)}>
      <Plus aria-hidden="true" className="size-4.5" />
      Ajouter un document
    </Button>
  ) : null;

  return (
    <CorpsPage>
      <EntetePage titre="Documents" actions={ajouter} />
      {equipe && reglages.data && !reglages.data.storage_available ? (
        <Alerte ton="attention" titre="Le stockage n'est pas configuré.">
          Le dépôt et le téléchargement sont indisponibles. La liste reste
          consultable.
        </Alerte>
      ) : equipe && reglages.data && !reglages.data.scanner_available ? (
        <Alerte ton="attention" titre="Aucun antivirus n'est configuré.">
          Les documents déposés restent bloqués jusqu&apos;à leur analyse.
        </Alerte>
      ) : null}
      <TableauListe
        liste={liste}
        legende="Documents"
        entite={{ singulier: "document", pluriel: "documents" }}
        recherche="Rechercher un document"
        filtres={
          equipe
            ? [
                {
                  cle: "owner_type",
                  libelle: "Rattaché à",
                  options: Object.entries(LIBELLES_ENTITES).map(
                    ([valeur, libelle]) => ({ valeur, libelle }),
                  ),
                },
                {
                  cle: "category",
                  libelle: "Catégorie",
                  options: (reglages.data?.categories ?? []).map(
                    ({ code, label }) => ({ valeur: code, libelle: label }),
                  ),
                },
                {
                  cle: "status",
                  libelle: "Statut",
                  options: [
                    { valeur: "available", libelle: "Disponible" },
                    { valeur: "uploaded", libelle: "En attente d'analyse" },
                    { valeur: "quarantined", libelle: "Refusé ou bloqué" },
                  ],
                },
              ]
            : []
        }
        cle={(courant) => courant.id}
        vide={
          <EmptyState
            icon={FileText}
            title="Aucun document pour l'instant."
            description={
              equipe
                ? "Déposez un règlement, une pièce d'un élève ou d'un employé."
                : "Les documents partagés par l'établissement apparaîtront ici."
            }
          />
        }
        actions={(courant) => <ActionsDocument document={courant} />}
        colonnes={[
          {
            cle: "title",
            titre: "Document",
            triable: true,
            rendu: (courant) => <TitreDocument document={courant} />,
          },
          {
            cle: "category",
            titre: "Catégorie",
            triable: true,
            rendu: (courant) => courant.category_label,
          },
          {
            cle: "owner",
            titre: "Rattaché à",
            triable: true,
            rendu: ({ owner }) => <Rattachement owner={owner} />,
          },
          ...(equipe
            ? [
                {
                  cle: "access_level",
                  titre: "Accès",
                  secondaire: true,
                  mobile: "masquee" as const,
                  rendu: libelleAcces,
                },
              ]
            : []),
          {
            cle: "size_bytes",
            titre: "Taille",
            triable: true,
            alignement: "droite",
            secondaire: true,
            mobile: "masquee",
            rendu: (courant) => formatTaille(courant.size_bytes),
          },
          {
            cle: "created_at",
            titre: "Ajouté le",
            triable: true,
            rendu: (courant) => formatDate(courant.created_at),
          },
          {
            cle: "status",
            titre: "Statut",
            mobile: "valeur",
            rendu: (courant) => <StatutDocument document={courant} avecMotif />,
          },
        ]}
      />
      <FeuilleDepot ouverte={depot} surOuverture={setDepot} />
    </CorpsPage>
  );
}
