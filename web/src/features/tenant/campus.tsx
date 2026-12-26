"use client";

import { z } from "zod";
import { Building2, CircleOff, Pencil, Plus, Star } from "lucide-react";
import {
  ActionsFormulaire,
  ChampTexte,
  Formulaire,
  texteOptionnel,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { MenuActions } from "@/components/patterns/menu-actions";
import { SectionPage } from "@/components/patterns/page";
import { SkeletonTable } from "@/components/patterns/skeleton-table";
import { Statut } from "@/components/patterns/status-badge";
import { Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import type { CampusEcole } from "@/features/tenant/types";
import { useDialogue } from "@/features/tenant/use-dialogue";
import { VersionPerimee } from "@/features/tenant/version-perimee";
import { useEcriture, useInvalider, useLecture } from "@/lib/api/requetes";
import { usePermissions } from "@/lib/session";

const CHEMIN = "/school/campuses";

type Edition = { campus: CampusEcole | null };

/** Ce que l'API attend pour modifier un campus, à partir de sa fiche. */
type Changement = CampusEcole & { succes: string };

export function SectionCampus() {
  const { peut } = usePermissions();
  const modifiable = peut("tenant.settings.update");
  const lecture = useLecture<{ items: CampusEcole[] }>(CHEMIN);
  const edition = useDialogue<Edition>();
  const desactivation = useDialogue<CampusEcole>();
  const changer = useEcriture<Changement, CampusEcole>({
    methode: "PUT",
    chemin: ({ id }) => `${CHEMIN}/${id}`,
    corps: ({ code, name, address, phone, is_main, active, version }) => ({
      code,
      name,
      address,
      phone,
      is_main,
      active,
      version,
    }),
    invalide: [CHEMIN],
    succes: (_campus, { succes }) => succes,
    apresSucces: desactivation.fermer,
  });

  const ajouter = modifiable ? (
    <Button
      variant="secondary"
      onClick={() => edition.ouvrir({ campus: null })}
    >
      <Plus aria-hidden="true" className="size-4.5" />
      Ajouter un campus
    </Button>
  ) : null;
  const vide = lecture.data?.items.length === 0;

  return (
    <SectionPage
      titre="Campus"
      aide="Les sites de l'école. Sur un seul site, il n'y a rien à faire : « Principal » suffit."
      actions={vide ? null : ajouter}
    >
      <EtatLecture
        lecture={lecture}
        titreErreur="Les campus n'ont pas pu être chargés."
        chargement={<SkeletonTable rows={2} label="Chargement des campus…" />}
        estVide={({ items }) => items.length === 0}
        vide={
          <EmptyState
            icon={Building2}
            title="Aucun campus n'est enregistré."
            description="Ajoutez-en un si l'école est répartie sur plusieurs sites."
            action={ajouter}
          />
        }
      >
        {({ items }) => (
          <Tableau
            legende="Campus de l'établissement"
            lignes={items}
            cle={(campus) => campus.id}
            colonnes={[
              { cle: "name", titre: "Nom", rendu: (c) => c.name },
              { cle: "code", titre: "Code", rendu: (c) => c.code },
              {
                cle: "address",
                titre: "Adresse",
                secondaire: true,
                rendu: (c) => c.address ?? "—",
              },
              {
                cle: "phone",
                titre: "Téléphone",
                secondaire: true,
                mobile: "masquee",
                rendu: (c) => c.phone ?? "—",
              },
              {
                cle: "class_count",
                titre: "Classes",
                alignement: "droite",
                mobile: "precision",
                rendu: (c) => c.class_count,
              },
              {
                cle: "statut",
                titre: "Statut",
                mobile: "valeur",
                rendu: (c) =>
                  c.active ? (
                    <Statut>{c.is_main ? "Principal" : "Actif"}</Statut>
                  ) : (
                    <Statut ton="neutral" icone={CircleOff}>
                      Désactivé
                    </Statut>
                  ),
              },
            ]}
            actions={
              modifiable
                ? (campus) => (
                    <MenuActions
                      libelle={`Actions pour ${campus.name}`}
                      actions={[
                        {
                          libelle: "Modifier",
                          icone: Pencil,
                          surChoix: () => edition.ouvrir({ campus }),
                        },
                        campus.active &&
                          !campus.is_main && {
                            libelle: "Définir comme principal",
                            icone: Star,
                            surChoix: () =>
                              changer.mutate({
                                ...campus,
                                is_main: true,
                                succes: `${campus.name} est le campus principal.`,
                              }),
                          },
                        !campus.active && {
                          libelle: "Réactiver",
                          icone: Building2,
                          surChoix: () =>
                            changer.mutate({
                              ...campus,
                              active: true,
                              succes: `${campus.name} est de nouveau actif.`,
                            }),
                        },
                        campus.active &&
                          !campus.is_main && {
                            libelle: "Désactiver",
                            icone: CircleOff,
                            destructive: true,
                            surChoix: () => {
                              changer.reset();
                              desactivation.ouvrir(campus);
                            },
                          },
                      ]}
                    />
                  )
                : undefined
            }
          />
        )}
      </EtatLecture>
      {changer.error && !desactivation.ouvert ? (
        <p role="alert" className="text-small text-danger">
          {changer.error.message}
        </p>
      ) : null}
      <Sheet
        open={edition.ouvert}
        onOpenChange={(ouvert) => {
          if (!ouvert) edition.fermer();
        }}
      >
        {edition.objet ? (
          <SheetContent
            titre={
              edition.objet.campus ? "Modifier le campus" : "Ajouter un campus"
            }
          >
            <FormulaireCampus
              campus={edition.objet.campus}
              surFin={edition.fermer}
            />
          </SheetContent>
        ) : null}
      </Sheet>
      <ConfirmDialog
        open={desactivation.ouvert}
        onOpenChange={(ouvert) => {
          if (!ouvert) desactivation.fermer();
        }}
        title={`Désactiver ${desactivation.objet?.name ?? "ce campus"} ?`}
        description="Il ne sera plus proposé pour les classes, les salles et les caisses. Son historique est conservé et vous pourrez le réactiver."
        confirmLabel="Désactiver le campus"
        variant="destructive"
        loading={changer.isPending}
        loadingLabel="Désactivation…"
        error={changer.error?.message}
        onConfirm={() => {
          const campus = desactivation.objet;
          if (!campus) return;
          changer.mutate({
            ...campus,
            active: false,
            succes: `${campus.name} est désactivé.`,
          });
        }}
      />
    </SectionPage>
  );
}

const schemaCampus = z.object({
  name: texteRequis("Indiquez le nom du campus.", 120),
  code: z
    .string()
    .trim()
    .toUpperCase()
    .regex(
      /^[A-Z0-9-]{1,12}$/,
      "Indiquez un code de 1 à 12 lettres, chiffres ou tirets, par exemple GOMBE.",
    ),
  address: texteOptionnel(300),
  phone: texteOptionnel(40),
});

function FormulaireCampus({
  campus,
  surFin,
}: {
  campus: CampusEcole | null;
  surFin: () => void;
}) {
  const invalider = useInvalider();
  const formulaire = useFormulaire({
    schema: schemaCampus,
    valeurs: {
      name: campus?.name ?? "",
      code: campus?.code ?? "",
      address: campus?.address ?? "",
      phone: campus?.phone ?? "",
    },
  });
  const enregistrer = useEcriture<z.output<typeof schemaCampus>, CampusEcole>({
    methode: campus ? "PUT" : "POST",
    chemin: campus ? `${CHEMIN}/${campus.id}` : CHEMIN,
    corps: (saisie) => (campus ? { ...saisie, version: campus.version } : saisie),
    invalide: [CHEMIN],
    succes: campus ? "Campus enregistré." : "Campus ajouté.",
    apresSucces: surFin,
  });
  return (
    <div className="flex flex-col gap-4">
      <VersionPerimee
        erreur={enregistrer.error}
        surRechargement={() => {
          void invalider(CHEMIN);
          surFin();
        }}
      />
      <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
        <div className="flex flex-col gap-4">
          <ChampTexte nom="name" libelle="Nom" maxLength={120} />
          <ChampTexte
            nom="code"
            libelle="Code"
            aide="Court et unique, par exemple GOMBE."
            className="md:max-w-60"
            maxLength={12}
          />
          <ChampTexte nom="address" libelle="Adresse" facultatif />
          <ChampTexte
            nom="phone"
            libelle="Téléphone"
            type="tel"
            inputMode="tel"
            className="md:max-w-60"
            facultatif
          />
        </div>
        <ActionsFormulaire
          libelle={campus ? "Enregistrer le campus" : "Ajouter le campus"}
          surAnnulation={surFin}
        />
      </Formulaire>
    </div>
  );
}
