"use client";

/** Grille des frais de l'année (US-13-01) et catégories d'élèves. */

import * as React from "react";
import { Archive, ArchiveRestore, History, Pencil, Plus } from "lucide-react";
import Link from "next/link";
import { Alerte } from "@/components/patterns/alerte";
import { APLATS, type Aplat } from "@/components/patterns/aplats";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { LigneListe, ListeGroupee } from "@/components/patterns/liste-groupee";
import { MenuActions } from "@/components/patterns/menu-actions";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { useEcriture, useInvalider, useLecture } from "@/lib/api/requetes";
import { formatMontant } from "@/lib/format";
import { useAnnee, usePermissions } from "@/lib/session";
import { cn } from "@/lib/utils";
import {
  TYPES_FRAIS,
  decrireApplicabilite,
  pluriel,
} from "@/features/finance/affichage";
import type { Frais, TypeFrais } from "@/features/finance/types";
import {
  DialogueVersions,
  resumeEcheances,
} from "@/features/finance/versions-frais";

/** Chaque nature de frais a sa couleur, la même dans toute la grille. */
const APLATS_FRAIS: Record<TypeFrais, Aplat> = {
  tuition: "menthe",
  registration: "ciel",
  exam: "lilas",
  transport: "peche",
  uniform: "rose",
  canteen: "sauge",
  activity: "beurre",
  other: "brume",
};

/** Corps complet attendu par `PUT /finance/fees/{id}`. */
export function enSaisieFrais(frais: Frais) {
  return {
    code: frais.code,
    name: frais.name,
    fee_type: frais.fee_type,
    amount_minor: frais.amount_minor,
    currency: frais.currency,
    mandatory: frais.mandatory,
    version: frais.version,
    applicabilities: frais.applicabilities.map((critere) => ({
      class_id: critere.class?.id ?? null,
      level: critere.level ?? null,
      grade_id: critere.grade?.id ?? null,
      section_id: critere.section?.id ?? null,
      student_category_id: critere.student_category?.id ?? null,
      campus_id: critere.campus?.id ?? null,
    })),
    installments: frais.installments.map(({ label, due_date, amount_minor }) => ({
      label,
      due_date,
      amount_minor,
    })),
  };
}

/** Un frais jamais modifié n'a pas d'histoire ; une famille ne la lit pas. */
const aDesVersions = (frais: Frais) =>
  frais.version > 1 && frais.used_by_invoices !== undefined;

export function GrilleFrais() {
  const { annee, lectureSeule } = useAnnee();
  const { peut } = usePermissions();
  const gerer = peut("fee.manage") && !lectureSeule;
  const [aArchiver, setAArchiver] = React.useState<Frais | null>(null);
  const [relu, setRelu] = React.useState<string | null>(null);
  const invalider = useInvalider();
  const lecture = useLecture<{ items: Frais[] }>(
    annee ? "/finance/fees" : null,
    { parametres: { year_id: annee?.id } },
  );
  // Relu dans la grille : un collègue a pu changer le frais depuis son ouverture.
  const aRelire = lecture.data?.items.find(({ id }) => id === relu);
  const archiver = useEcriture<Frais, Frais>({
    chemin: (frais) => `/finance/fees/${frais.id}/archive`,
    corps: () => ({}),
    invalide: ["/finance/fees"],
    succes: "Frais archivé.",
    apresSucces: () => setAArchiver(null),
  });
  const reactiver = useEcriture<Frais, Frais>({
    methode: "PUT",
    chemin: (frais) => `/finance/fees/${frais.id}`,
    corps: (frais) => ({ ...enSaisieFrais(frais), active: true }),
    invalide: ["/finance/fees"],
    succes: "Frais réactivé.",
  });
  const ajouter = gerer ? (
    <Button asChild>
      <Link href="/configuration/finances/frais/nouveau">
        <Plus aria-hidden="true" className="size-4.5" />
        Ajouter un frais
      </Link>
    </Button>
  ) : null;

  if (!annee) {
    return (
      <EmptyState
        title="Aucune année scolaire n'est active."
        description="Un frais appartient à une année : créez-la d'abord."
      />
    );
  }
  return (
    <>
      <EtatLecture
        lecture={lecture}
        titreErreur="La grille des frais n'a pas pu être chargée."
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            title="Aucun frais pour cette année."
            description="Commencez par le minerval : montant, élèves concernés et échéances."
            action={ajouter}
          />
        }
      >
        {({ items }) => (
          <div className="flex flex-col gap-4">
            <div className="flex flex-wrap items-center justify-between gap-3">
              <p className="text-small text-texte-2">
                Un changement ne vaut que pour les factures créées ensuite.
              </p>
              {ajouter}
            </div>
            {reactiver.error ? (
              <Alerte ton="danger" titre={reactiver.error.message} />
            ) : null}
            <Tableau
              legende="Frais de l'année"
              lignes={items}
              cle={(frais) => frais.id}
              colonnes={[
                {
                  cle: "name",
                  titre: "Frais",
                  rendu: (frais) => (
                    <span className="flex flex-col items-start gap-1.5 py-1.5">
                      <span className="text-headline font-semibold">
                        {frais.name}
                      </span>
                      <span className="flex flex-wrap items-center gap-x-2 text-caption font-normal text-texte-2">
                        <span
                          className={cn(
                            "inline-flex h-6 items-center rounded-full px-2.5 font-semibold",
                            APLATS[APLATS_FRAIS[frais.fee_type]],
                          )}
                        >
                          {TYPES_FRAIS[frais.fee_type]}
                        </span>
                        {frais.code}
                      </span>
                    </span>
                  ),
                },
                {
                  cle: "scope",
                  titre: "Élèves concernés",
                  className: "max-w-80 whitespace-normal",
                  rendu: (frais) => decrireApplicabilite(frais.applicabilities),
                },
                {
                  cle: "installments",
                  titre: "Échéances",
                  secondaire: true,
                  mobile: "masquee",
                  rendu: resumeEcheances,
                },
                {
                  cle: "amount",
                  titre: "Montant",
                  alignement: "droite",
                  mobile: "valeur",
                  rendu: (frais) => (
                    <span className="text-headline font-semibold">
                      {formatMontant(frais.amount_minor, frais.currency)}
                    </span>
                  ),
                },
                {
                  cle: "state",
                  titre: "État",
                  rendu: (frais) =>
                    frais.active ? (
                      <Statut>
                        {frais.mandatory ? "Obligatoire" : "Facultatif"}
                      </Statut>
                    ) : (
                      <Statut ton="neutral" icone={Archive}>
                        Archivé
                      </Statut>
                    ),
                },
              ]}
              actions={
                gerer || items.some(aDesVersions)
                  ? (frais) => (
                      <MenuActions
                        libelle={`Actions pour ${frais.name}`}
                        actions={[
                          gerer &&
                            frais.active && {
                              libelle: "Modifier",
                              icone: Pencil,
                              href: `/configuration/finances/frais/${frais.id}`,
                            },
                          gerer &&
                            !frais.active && {
                              libelle: "Réactiver",
                              icone: ArchiveRestore,
                              surChoix: () => reactiver.mutate(frais),
                            },
                          aDesVersions(frais) && {
                            libelle: "Voir les versions",
                            icone: History,
                            surChoix: () => {
                              void invalider("/finance/fees");
                              setRelu(frais.id);
                            },
                          },
                          gerer && frais.active && {
                            libelle: "Archiver",
                            icone: Archive,
                            destructive: true,
                            surChoix: () => {
                              archiver.reset();
                              setAArchiver(frais);
                            },
                          },
                        ]}
                      />
                    )
                  : undefined
              }
            />
          </div>
        )}
      </EtatLecture>
      <ConfirmDialog
        open={aArchiver !== null}
        onOpenChange={(ouvert) => !ouvert && setAArchiver(null)}
        title="Archiver ce frais ?"
        description={
          aArchiver ? (
            <p>
              « {aArchiver.name} » ne sera plus proposé à la facturation.
              {aArchiver.used_by_invoices
                ? ` ${pluriel(aArchiver.used_by_invoices, "facture existante reste due", "factures existantes restent dues")}.`
                : ""}
            </p>
          ) : null
        }
        variant="destructive"
        confirmLabel="Archiver le frais"
        loading={archiver.isPending}
        loadingLabel="Archivage…"
        error={archiver.error?.message}
        onConfirm={() => aArchiver && archiver.mutate(aArchiver)}
      />
      {aRelire ? (
        <DialogueVersions
          frais={aRelire}
          surFermeture={() => setRelu(null)}
        />
      ) : null}
    </>
  );
}

type Categorie = { id: string; name: string; active: boolean };

/** Lecture seule : les catégories se tiennent dans « Catégories et contrats ». */
export function CategoriesEleves() {
  const { peut, peutUn } = usePermissions();
  const lecture = useLecture<{ items: Categorie[] }>(
    peut("student.read") ? "/students/categories" : null,
  );
  const gerer = (libelle: string) =>
    peutUn(["fee.manage", "student.update"]) ? (
      <Button variant="secondary" asChild>
        <Link href="/configuration/listes">{libelle}</Link>
      </Button>
    ) : undefined;
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Les catégories d'élèves n'ont pas pu être chargées."
      estVide={({ items }) => items.length === 0}
      vide={
        <EmptyState
          title="Aucune catégorie d'élèves."
          description="Une catégorie (internes, enfants du personnel…) permet de réserver un frais à certains élèves."
          action={gerer("Créer une catégorie")}
        />
      }
    >
      {({ items }) => (
        <div className="flex max-w-fiche flex-col gap-4">
          <ListeGroupee
            titre="Catégories d'élèves"
            titreMasque
            aide="Les catégories s'attribuent dans la fiche de chaque élève et servent ici à cibler un frais."
          >
            {items.map((categorie) => (
              <LigneListe
                key={categorie.id}
                titre={categorie.name}
                valeur={categorie.active ? undefined : "Désactivée"}
              />
            ))}
          </ListeGroupee>
          <div>{gerer("Gérer les catégories")}</div>
        </div>
      )}
    </EtatLecture>
  );
}
