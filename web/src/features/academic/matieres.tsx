"use client";

/** Matières de l'établissement et offre de chaque grade (US-06-07, US-06-08). */

import * as React from "react";
import { Plus, X } from "lucide-react";
import { z } from "zod";
import {
  ActionsFormulaire,
  ChampInterrupteur,
  ChampTexte,
  Formulaire,
  RangeeChamps,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { EmptyState } from "@/components/patterns/empty-state";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { ChampRechercheListe } from "@/components/patterns/liste";
import { Onglets } from "@/components/patterns/onglets";
import { CorpsPage, EntetePage } from "@/components/patterns/page";
import { SOUS_LE_NOM, Tableau } from "@/components/patterns/tableau";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import { ActionsSerie } from "@/features/academic/actions-serie";
import { AnneesCloturees } from "@/features/academic/annees-cloturees";
import { NomMatiere } from "@/features/academic/couleurs";
import { correspond, useFiltresUrl } from "@/features/academic/filtres-url";
import {
  OffreParGrade,
  type BrouillonOffre,
} from "@/features/academic/offre-par-grade";
import {
  codeRequis,
  coefficientOptionnel,
  enChamp,
  heuresOptionnelles,
} from "@/features/academic/schemas";
import {
  compter,
  type Liste,
  type Matiere,
} from "@/features/academic/types";
import { VersionPerimee } from "@/features/academic/version-perimee";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import { formatDecimal } from "@/lib/format";
import { usePermissions } from "@/lib/session";

const schemaMatiere = z.object({
  name: texteRequis("Indiquez le nom de la matière.", 100),
  code: codeRequis(),
  default_coefficient: coefficientOptionnel(),
  weekly_hours: heuresOptionnelles(),
  active: z.boolean(),
});

function FormulaireMatiere({
  matiere,
  suivante = false,
  surFin,
  surSuite,
}: {
  matiere?: Matiere;
  /** Nouvelle saisie d'une série : le focus revient sur le nom. */
  suivante?: boolean;
  surFin: () => void;
  surSuite?: () => void;
}) {
  const formulaire = useFormulaire({
    schema: schemaMatiere,
    valeurs: {
      name: matiere?.name ?? "",
      code: matiere?.code ?? "",
      default_coefficient: enChamp(matiere?.default_coefficient),
      weekly_hours: enChamp(matiere?.weekly_hours),
      active: matiere?.active ?? true,
    },
  });
  const suite = React.useRef(false);
  const enregistrer = useEcriture<z.output<typeof schemaMatiere>, Matiere>({
    methode: matiere ? "PUT" : "POST",
    chemin: matiere
      ? `/academics/subjects/${matiere.id}`
      : "/academics/subjects",
    corps: (saisie) => ({ ...saisie, version: matiere?.version }),
    invalide: ["/academics"],
    succes: ({ name }) => `${name} enregistrée.`,
    apresSucces: () => (suite.current ? surSuite?.() : surFin()),
  });
  const { setFocus } = formulaire;
  React.useEffect(() => {
    if (suivante) setFocus("name");
  }, [suivante, setFocus]);

  return (
    <Formulaire formulaire={formulaire} surEnvoi={enregistrer.mutateAsync}>
      <VersionPerimee erreur={enregistrer.error} />
      <ChampTexte nom="name" libelle="Nom" maxLength={100} />
      <ChampTexte
        nom="code"
        libelle="Code"
        maxLength={20}
        aide="Court et unique, par exemple MATH."
      />
      <AnneesCloturees annees={matiere?.closed_years} champs={["name", "code"]} />
      <RangeeChamps>
        <ChampTexte
          nom="default_coefficient"
          libelle="Coefficient proposé"
          inputMode="decimal"
          facultatif
          aide="Repris par défaut dans les offres ; vide : 1."
        />
        <ChampTexte
          nom="weekly_hours"
          libelle="Heures par semaine"
          inputMode="decimal"
          facultatif
        />
      </RangeeChamps>
      {matiere ? (
        <>
          <ChampInterrupteur
            nom="active"
            libelle="Matière active"
            aide="Désactivée, elle n'est plus proposée ; les cours et résultats existants la gardent."
          />
          <ActionsFormulaire
            libelle="Enregistrer la matière"
            surAnnulation={surFin}
          />
        </>
      ) : (
        <ActionsSerie
          libelle="Enregistrer la matière"
          libelleSuite="Enregistrer et continuer"
          surChoix={(continuer) => {
            suite.current = continuer;
          }}
          surAnnulation={surFin}
        />
      )}
    </Formulaire>
  );
}

/** Matière modifiée, ou rang dans une série de créations. */
type Edition = { matiereId?: string; serie: number };

function useMatieres(sort?: string) {
  return useLecture<Liste<Matiere>>("/academics/subjects", {
    parametres: { include_inactive: true, sort },
    garderPrecedent: true,
  });
}

function ListeMatieres({
  surEdition,
}: {
  surEdition: ((edition: Edition) => void) | null;
}) {
  const { lire, modifier, sort, tri, surTri } = useFiltresUrl();
  const recherche = lire("q");
  const chercher = React.useCallback(
    (q: string) => modifier({ q: q || null }),
    [modifier],
  );
  const lecture = useMatieres(sort);
  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Les matières n'ont pas pu être chargées."
      estVide={(donnees) => donnees.items.length === 0}
      vide={
        <EmptyState
          title="Aucune matière n'est encore définie."
          description="Créez les matières de l'école, puis fixez leur coefficient dans chaque grade."
          action={
            surEdition ? (
              <Button
                variant="secondary"
                onClick={() => surEdition({ serie: 0 })}
              >
                Ajouter une matière
              </Button>
            ) : undefined
          }
        />
      }
    >
      {({ items }) => {
        const matieres = items.filter((matiere) =>
          correspond(`${matiere.name} ${matiere.code}`, recherche),
        );
        return (
          <div className="flex flex-col gap-3">
            <div className="flex flex-wrap items-center gap-2">
              <ChampRechercheListe
                valeur={recherche}
                surChangement={chercher}
                invite="Rechercher une matière"
              />
              {recherche ? (
                <Button variant="ghost" onClick={() => chercher("")}>
                  <X aria-hidden="true" className="size-4" />
                  Effacer
                </Button>
              ) : null}
              <p
                role="status"
                className="ml-auto text-small text-texte-2 tabular"
              >
                {compter(matieres.length, "matière")}
              </p>
            </div>
            {matieres.length === 0 ? (
              <EmptyState title="Aucune matière ne correspond." />
            ) : (
              <Tableau
                legende="Matières de l'établissement"
                className={SOUS_LE_NOM}
                lignes={matieres}
                cle={(matiere) => matiere.id}
                tri={tri}
                surTri={surTri}
                colonnes={[
                  {
                    cle: "name",
                    titre: "Matière",
                    triable: true,
                    rendu: (matiere) => (
                      <NomMatiere nom={matiere.name} eteinte={!matiere.active}>
                        {surEdition ? (
                          <button
                            type="button"
                            onClick={() =>
                              surEdition({ matiereId: matiere.id, serie: 0 })
                            }
                            className="min-h-8 rounded-sm text-left font-semibold text-texte-1 hover:underline pointer-coarse:min-h-11"
                          >
                            {matiere.name}
                          </button>
                        ) : undefined}
                      </NomMatiere>
                    ),
                  },
                  {
                    cle: "code",
                    titre: "Code",
                    triable: true,
                    rendu: (matiere) => (
                      <span className="font-mono text-caption">
                        {matiere.code}
                      </span>
                    ),
                  },
                  {
                    cle: "default_coefficient",
                    titre: "Coefficient proposé",
                    triable: true,
                    alignement: "droite",
                    mobile: "masquee",
                    rendu: (matiere) =>
                      formatDecimal(matiere.default_coefficient),
                  },
                  {
                    cle: "weekly_hours",
                    titre: "Heures",
                    triable: true,
                    alignement: "droite",
                    mobile: "masquee",
                    rendu: (matiere) =>
                      matiere.weekly_hours
                        ? `${formatDecimal(matiere.weekly_hours)} h`
                        : "—",
                  },
                  {
                    cle: "offering_count",
                    titre: "Offres",
                    triable: true,
                    alignement: "droite",
                    secondaire: true,
                    mobile: "masquee",
                    rendu: (matiere) => matiere.offering_count,
                  },
                  {
                    cle: "active",
                    titre: "Statut",
                    mobile: "valeur",
                    rendu: (matiere) =>
                      matiere.active ? (
                        <span className="text-texte-2">Active</span>
                      ) : (
                        <span className="text-texte-3">Désactivée</span>
                      ),
                  },
                ]}
              />
            )}
          </div>
        );
      }}
    </EtatLecture>
  );
}

export function EcranMatieres() {
  const { peut } = usePermissions();
  const modifiable = peut("academic.subject.manage");
  const [edition, setEdition] = React.useState<Edition | null>(null);
  const [brouillon, setBrouillon] = React.useState<BrouillonOffre | null>(null);
  const matieres = useMatieres();
  const matiere = matieres.data?.items.find(
    ({ id }) => id === edition?.matiereId,
  );
  const fermer = () => setEdition(null);
  return (
    <CorpsPage>
      <EntetePage
        titre="Matières"
        precision={
          matieres.data ? `${matieres.data.items.length} au total` : undefined
        }
        actions={
          modifiable ? (
            <Button variant="secondary" onClick={() => setEdition({ serie: 0 })}>
              <Plus aria-hidden="true" className="size-4.5" />
              Ajouter une matière
            </Button>
          ) : null
        }
      />
      <Onglets
        libelle="Matières et offres"
        onglets={[
          {
            cle: "matieres",
            libelle: "Matières",
            contenu: (
              <ListeMatieres surEdition={modifiable ? setEdition : null} />
            ),
          },
          {
            cle: "offres",
            libelle: "Offre par grade",
            contenu: (
              <OffreParGrade
                modifiable={modifiable}
                brouillon={brouillon}
                surBrouillon={setBrouillon}
              />
            ),
          },
        ]}
      />
      <Sheet
        open={edition !== null}
        onOpenChange={(ouvert) => {
          if (!ouvert) fermer();
        }}
      >
        {edition ? (
          <SheetContent
            titre={matiere ? "Modifier la matière" : "Ajouter une matière"}
          >
            <FormulaireMatiere
              key={`${edition.serie}-${matiere?.version}`}
              matiere={matiere}
              suivante={edition.serie > 0}
              surFin={fermer}
              surSuite={() => setEdition({ serie: edition.serie + 1 })}
            />
          </SheetContent>
        ) : null}
      </Sheet>
    </CorpsPage>
  );
}
