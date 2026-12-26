"use client";

/** Versions d'un frais (US-13-01) : ce qui a été facturé reste lisible. */

import { EtatLecture } from "@/components/patterns/etat-lecture";
import { Tableau } from "@/components/patterns/tableau";
import {
  Dialog,
  DialogContent,
  DialogDescription,
  DialogHeader,
  DialogTitle,
} from "@/components/ui/dialog";
import { useLecture } from "@/lib/api/requetes";
import { formatDate, formatMontant } from "@/lib/format";
import { decrireApplicabilite } from "@/features/finance/affichage";
import type { Frais, VersionFrais } from "@/features/finance/types";

export function resumeEcheances({
  installments,
}: Pick<Frais, "installments">): string {
  const [premiere] = installments;
  if (!premiere) return "—";
  return installments.length === 1
    ? `Le ${formatDate(premiere.due_date)}`
    : `${installments.length} échéances dès le ${formatDate(premiere.due_date)}`;
}

/** L'état actuel n'a encore été remplacé par personne. */
type Etat = Pick<VersionFrais, "version" | "content"> &
  Partial<Pick<VersionFrais, "changed_by" | "changed_at">>;

function situer({ content, changed_at, changed_by }: Etat): string {
  if (!changed_at) return content.active ? "En vigueur" : "Archivé";
  const auteur = changed_by ? ` par ${changed_by.label}` : "";
  const quand = `le ${formatDate(changed_at)}${auteur}`;
  return content.active ? `Remplacé ${quand}` : `Archivé, remplacé ${quand}`;
}

export function DialogueVersions({
  frais,
  surFermeture,
}: {
  frais: Frais;
  surFermeture: () => void;
}) {
  const lecture = useLecture<{ items: VersionFrais[] }>(
    `/finance/fees/${frais.id}/versions`,
  );
  return (
    <Dialog open onOpenChange={(ouvert) => !ouvert && surFermeture()}>
      <DialogContent size="lg">
        <DialogHeader>
          <DialogTitle>Versions de « {frais.name} »</DialogTitle>
          <DialogDescription>
            Une facture garde le montant et les échéances du frais au jour de sa
            création.
          </DialogDescription>
        </DialogHeader>
        <EtatLecture
          lecture={lecture}
          titreErreur="Les versions n'ont pas pu être chargées."
        >
          {({ items }) => (
            <div className="flex flex-col gap-3">
              <Tableau<Etat>
                legende="Versions du frais"
                lignes={[
                  // La grille n'est pas encore relue : cet état est déjà remplacé.
                  ...(items.some(({ version }) => version >= frais.version)
                    ? []
                    : [{ version: frais.version, content: frais }]),
                  ...items,
                ]}
                cle={({ version }) => String(version)}
                colonnes={[
                  {
                    cle: "version",
                    titre: "Version",
                    rendu: (etat) => (
                      <span className="flex flex-col py-1">
                        <span className="font-semibold">{etat.content.name}</span>
                        <span className="text-caption font-normal text-texte-2">
                          {situer(etat)}
                        </span>
                      </span>
                    ),
                  },
                  {
                    cle: "scope",
                    titre: "Élèves concernés",
                    className: "whitespace-normal",
                    rendu: ({ content }) =>
                      decrireApplicabilite(content.applicabilities),
                  },
                  {
                    cle: "installments",
                    titre: "Échéances",
                    rendu: ({ content }) => resumeEcheances(content),
                  },
                  {
                    cle: "amount",
                    titre: "Montant",
                    alignement: "droite",
                    mobile: "valeur",
                    rendu: ({ content }) => (
                      <span className="font-semibold">
                        {formatMontant(content.amount_minor, content.currency)}
                      </span>
                    ),
                  },
                ]}
              />
              {items.length < frais.version - 1 ? (
                <p className="text-small text-texte-2">
                  Les changements plus anciens se lisent dans le journal
                  d&apos;audit.
                </p>
              ) : null}
            </div>
          )}
        </EtatLecture>
      </DialogContent>
    </Dialog>
  );
}
