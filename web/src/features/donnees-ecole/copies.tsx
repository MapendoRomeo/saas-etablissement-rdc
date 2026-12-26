"use client";

/**
 * Demander et recevoir la copie des données d'une école (FR-SAAS-005, FR-SBS-006).
 * Le même écran sert l'école ouverte et l'école fermée : seul le chemin change.
 */

import * as React from "react";
import { Clock, FolderArchive } from "lucide-react";
import { Alerte, AlerteErreur } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { LigneListe, ListeGroupee } from "@/components/patterns/liste-groupee";
import { SectionPage } from "@/components/patterns/page";
import { Statut } from "@/components/patterns/status-badge";
import { formatTaille } from "@/components/patterns/televersement";
import { Button } from "@/components/ui/button";
import { Checkbox } from "@/components/ui/checkbox";
import { useConfirmationIdentite } from "@/features/cash/confirmation";
import {
  enPreparation,
  type Copie,
  type EtatDesCopies,
} from "@/features/donnees-ecole/types";
import { appelApi } from "@/lib/api/client";
import {
  ErreurApi,
  useEcriture,
  useInvalider,
  useLecture,
} from "@/lib/api/requetes";
import { formatDate, formatDateHeure, formatNombre } from "@/lib/format";

const RELECTURE_MS = 5_000;

const compter = (nombre: number, un: string, plusieurs: string) =>
  `${formatNombre(nombre)} ${nombre > 1 ? plusieurs : un}`;

/** Ce que la copie contient, dit avant qu'on la demande. */
function Contenu({ contents }: { contents: EtatDesCopies["contents"] }) {
  return (
    <div className="flex flex-col gap-3 text-body text-texte-2">
      <p>
        Tous les tableaux de l&apos;école, à ouvrir dans Excel :{" "}
        {compter(contents.students, "élève", "élèves")} et leurs familles,{" "}
        {compter(contents.employees, "membre du personnel", "membres du personnel")},
        présences, notes, bulletins, factures, paiements, paie et journal.
      </p>
      <Alerte ton="attention" titre="Gardez ces fichiers en lieu sûr">
        Ils contiennent des montants, des salaires, des notes et des informations
        médicales. Aucun mot de passe n&apos;y figure.
      </Alerte>
    </div>
  );
}

function detailDe(copie: Copie): string {
  const demande = `${
    copie.origin === "platform" ? "Lancée par la plateforme" : "Demandée"
  } le ${formatDateHeure(copie.requested_at)}`;
  switch (copie.status) {
    case "completed": {
      const absents =
        copie.missing_count > 0
          ? ` · ${compter(copie.missing_count, "document introuvable, dit dans l'archive", "documents introuvables, dits dans l'archive")}`
          : "";
      const documents = copie.documents
        ? ` · ${compter(copie.document_count, "document ou photo", "documents et photos")}`
        : " · sans les documents";
      const plusieurs =
        copie.files.length > 1
          ? `. Réunissez le contenu des ${copie.files.length} fichiers dans un même dossier.`
          : "";
      return `${compter(copie.table_count, "tableau", "tableaux")}${documents}${absents} · disponible jusqu'au ${formatDate(copie.expires_at ?? "")}${plusieurs}`;
    }
    case "expired":
      return `${demande} · effacée le ${formatDate(copie.expires_at ?? "")}`;
    case "failed":
      return `${demande}. ${copie.error ?? ""}`;
    default:
      return demande;
  }
}

/** Une copie prête : un fichier, ou plusieurs quand l'école a beaucoup de documents. */
function Fichiers({
  copie,
  surTelechargement,
}: {
  copie: Copie;
  surTelechargement: (numero: number) => Promise<void>;
}) {
  const [enCours, setEnCours] = React.useState<number | null>(null);
  const total = copie.files.length;
  return (
    <>
      {copie.files.map(({ sequence, size_bytes, downloaded_at }) => {
        const titre =
          total > 1 ? `Fichier ${sequence} sur ${total}` : "Archive ZIP";
        return (
          <LigneListe
            key={sequence}
            icone={FolderArchive}
            titre={titre}
            detail={`${formatTaille(size_bytes)}${
              downloaded_at
                ? ` · téléchargé le ${formatDate(downloaded_at)}`
                : ""
            }`}
            actions={
              <Button
                variant="secondary"
                loading={enCours === sequence}
                loadingText="Ouverture…"
                aria-label={`Télécharger : ${titre}, copie du ${formatDate(copie.requested_at)}`}
                onClick={async () => {
                  setEnCours(sequence);
                  await surTelechargement(sequence);
                  setEnCours(null);
                }}
              >
                Télécharger
              </Button>
            }
          />
        );
      })}
    </>
  );
}

export function CopiesDesDonnees({ base }: { base: string }) {
  const [attendue, setAttendue] = React.useState(false);
  const [documents, setDocuments] = React.useState(true);
  const [erreur, setErreur] = React.useState<ErreurApi | null>(null);
  const idCase = React.useId();
  const lecture = useLecture<EtatDesCopies>(base, {
    intervalle: attendue ? RELECTURE_MS : false,
  });
  const enCours = lecture.data?.items.some(enPreparation) ?? false;
  if (enCours !== attendue) setAttendue(enCours);

  const invalider = useInvalider();
  const demander = useEcriture<{ documents: boolean }, { id: string }>({
    chemin: base,
    invalide: [base],
  });
  const { executer, dialogue } = useConfirmationIdentite(
    "school.data_export",
    "Cette copie réunit toutes les données de l'école : confirmez votre identité.",
  );

  async function tenter(geste: () => Promise<unknown>) {
    setErreur(null);
    try {
      await executer(geste);
    } catch (echec) {
      if (!(echec instanceof ErreurApi)) throw echec;
      setErreur(echec);
    }
  }

  /** L'adresse signée est demandée au clic : elle ne vaut que cinq minutes. */
  const telecharger = (copie: Copie) => (numero: number) =>
    tenter(async () => {
      const reponse = await appelApi<{ url: string; file_name: string }>(
        "GET",
        `${base}/${copie.id}/files/${numero}/download`,
      );
      if (!reponse.ok) throw new ErreurApi(reponse);
      const lien = document.createElement("a");
      lien.href = reponse.donnees.url;
      lien.rel = "noopener noreferrer";
      lien.download = reponse.donnees.file_name;
      document.body.append(lien);
      lien.click();
      lien.remove();
      await invalider(base);
    });

  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Les copies de l'école n'ont pas pu être lues."
    >
      {({ contents, available, items, limit }) => {
        const joints = contents.documents + contents.photos;
        return (
          <div className="flex flex-col gap-10">
            <SectionPage titre="Demander une copie">
              <Contenu contents={contents} />
              {available ? (
                <div className="flex flex-col items-start gap-4">
                  {joints > 0 ? (
                    <div className="flex min-h-11 items-start gap-3">
                      <Checkbox
                        id={idCase}
                        checked={documents}
                        disabled={enCours}
                        onCheckedChange={(coche) => setDocuments(coche === true)}
                        className="mt-0.5"
                      />
                      <label htmlFor={idCase} className="text-small">
                        <span className="font-semibold text-texte-1">
                          Joindre les documents déposés et les photos
                        </span>
                        <span className="block text-texte-2">
                          {compter(joints, "fichier", "fichiers")},{" "}
                          {formatTaille(contents.files_bytes)} environ. Sinon, seule
                          leur liste est copiée.
                        </span>
                      </label>
                    </div>
                  ) : null}
                  <Button
                    disabled={enCours}
                    loading={demander.isPending}
                    loadingText="Envoi…"
                    onClick={() =>
                      void tenter(() =>
                        demander.mutateAsync({ documents: documents && joints > 0 }),
                      )
                    }
                  >
                    Préparer la copie
                  </Button>
                  <p className="text-caption text-texte-2">
                    {enCours
                      ? "Une copie est en préparation. Vous pouvez quitter cette page : un e-mail vous dira quand elle est prête."
                      : "La préparation prend quelques minutes. Un e-mail prévient les propriétaires de l'école, et la copie s'efface après sept jours."}
                  </p>
                </div>
              ) : (
                <Alerte ton="info" titre="La copie n'est pas disponible pour le moment">
                  Le stockage des fichiers n&apos;est pas encore en service. Écrivez à
                  la plateforme pour savoir quand la demander.
                </Alerte>
              )}
              {erreur ? (
                <AlerteErreur
                  titre={erreur.message}
                  details={erreur.details}
                  requestId={erreur.statut >= 500 ? erreur.requestId : undefined}
                />
              ) : null}
            </SectionPage>

            {items.length > 0 ? (
              <div aria-live="polite">
                <ListeGroupee
                  titre="Copies de l'école"
                  aide={
                    items.length >= limit ? `Les ${limit} plus récentes.` : undefined
                  }
                >
                  {items.map((copie) => (
                    <React.Fragment key={copie.id}>
                      <LigneListe
                        titre={`Copie du ${formatDate(copie.requested_at)}`}
                        detail={detailDe(copie)}
                        valeur={
                          enPreparation(copie) ? (
                            <Statut ton="info" icone={Clock}>
                              En préparation
                            </Statut>
                          ) : undefined
                        }
                      />
                      {copie.status === "completed" ? (
                        <Fichiers
                          copie={copie}
                          surTelechargement={telecharger(copie)}
                        />
                      ) : null}
                    </React.Fragment>
                  ))}
                </ListeGroupee>
              </div>
            ) : null}
            {dialogue}
          </div>
        );
      }}
    </EtatLecture>
  );
}
