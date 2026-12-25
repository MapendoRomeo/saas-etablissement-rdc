"use client";

/**
 * Logo et signature de l'école (US-06-01), imprimés sur ses documents. Le
 * fichier est vérifié par l'API ; un document déjà émis garde les images de son
 * jour d'émission.
 */

import * as React from "react";
import { z } from "zod";
import {
  ActionsFormulaire,
  Champ,
  ChampTexte,
  Formulaire,
  texteRequis,
  useFormulaire,
} from "@/components/formulaire";
import { ConfirmDialog } from "@/components/patterns/confirm-dialog";
import { SectionPage } from "@/components/patterns/page";
import { Televersement } from "@/components/patterns/televersement";
import { Button } from "@/components/ui/button";
import { Sheet, SheetContent } from "@/components/ui/sheet";
import type { Ecole } from "@/features/tenant/types";
import { useDialogue } from "@/features/tenant/use-dialogue";
import { urlApi } from "@/lib/api/client";
import { useEcriture } from "@/lib/api/requetes";
import { cn } from "@/lib/utils";

type Genre = "logo" | "signature";

const TAILLE_MAX = 512 * 1024;
const chemin = (genre: Genre) => `/school/images/${genre}`;

const TEXTES = {
  logo: {
    titre: "Logo",
    emploi:
      "En tête des bulletins, des reçus, des factures, des fiches de paie et des rapports.",
    ajouter: "Ajouter le logo",
    remplacer: "Remplacer le logo",
    enregistrer: "Enregistrer le logo",
    enregistre: "Logo enregistré.",
    retirer: "Retirer le logo",
    retire: "Logo retiré.",
  },
  signature: {
    titre: "Signature",
    emploi: "En bas des bulletins publiés et des reçus.",
    ajouter: "Ajouter une signature",
    remplacer: "Modifier la signature",
    enregistrer: "Enregistrer la signature",
    enregistre: "Signature enregistrée.",
    retirer: "Retirer la signature",
    retire: "Signature retirée.",
  },
} as const;

export function SectionImages({ ecole }: { ecole: Ecole }) {
  const edition = useDialogue<Genre>();
  const retrait = useDialogue<Genre>();
  const retirer = useEcriture<Genre>({
    methode: "DELETE",
    chemin,
    corps: () => undefined,
    invalide: ["/school"],
    succes: (_reponse, genre) => TEXTES[genre].retire,
    apresSucces: retrait.fermer,
  });
  const commun = {
    surEdition: edition.ouvrir,
    surRetrait: (genre: Genre) => {
      retirer.reset();
      retrait.ouvrir(genre);
    },
  };
  return (
    <SectionPage titre="Logo et signature">
      <ul className="flex flex-col">
        <LigneImage genre="logo" id={ecole.logo?.id} {...commun} />
        <LigneImage genre="signature" id={ecole.signature?.id} {...commun}>
          {ecole.signature ? (
            <p className="text-small font-medium">
              {ecole.signature.signatory_name},{" "}
              {ecole.signature.signatory_title}
            </p>
          ) : null}
        </LigneImage>
      </ul>
      <Sheet
        open={edition.ouvert}
        onOpenChange={(ouvert) => {
          if (!ouvert) edition.fermer();
        }}
      >
        {edition.objet ? (
          <SheetContent
            titre={
              ecole[edition.objet]
                ? TEXTES[edition.objet].remplacer
                : TEXTES[edition.objet].ajouter
            }
            description="Pour les prochains documents. Ceux déjà émis ne changent pas."
          >
            <FormulaireImage
              genre={edition.objet}
              signature={ecole.signature}
              surFin={edition.fermer}
            />
          </SheetContent>
        ) : null}
      </Sheet>
      <ConfirmDialog
        open={retrait.ouvert}
        onOpenChange={(ouvert) => {
          if (!ouvert) retrait.fermer();
        }}
        title={`${TEXTES[retrait.objet ?? "logo"].retirer} ?`}
        description="Les prochains documents s'imprimeront sans. Ceux déjà émis ne changent pas."
        confirmLabel={TEXTES[retrait.objet ?? "logo"].retirer}
        variant="destructive"
        loading={retirer.isPending}
        loadingLabel="Retrait…"
        error={retirer.error?.message}
        onConfirm={() => {
          if (retrait.objet) retirer.mutate(retrait.objet);
        }}
      />
    </SectionPage>
  );
}

function LigneImage({
  genre,
  id,
  surEdition,
  surRetrait,
  children,
}: {
  genre: Genre;
  /** Absent : l'école n'a pas encore cette image. */
  id?: string;
  surEdition: (genre: Genre) => void;
  surRetrait: (genre: Genre) => void;
  children?: React.ReactNode;
}) {
  const textes = TEXTES[genre];
  return (
    <li className="flex flex-col gap-4 border-b border-separateur py-4 first:pt-0 last:border-b-0 last:pb-0 md:flex-row md:items-center">
      <div
        className={cn(
          "flex h-24 w-40 shrink-0 items-center justify-center rounded-lg p-2",
          // Une feuille blanche, même en sombre : l'aperçu de l'impression.
          id ? "bg-papier ring-1 ring-separateur" : "hachure text-texte-3 opacity-45",
        )}
      >
        {id ? (
          // eslint-disable-next-line @next/next/no-img-element -- lue avec la session
          <img
            src={urlApi(chemin(genre), { v: id })}
            alt={`${textes.titre} de l'école`}
            // Un PDF ignore l'orientation notée par un téléphone : l'aperçu
            // aussi, pour montrer une photo de travers avant de l'imprimer.
            className="max-h-full max-w-full object-contain [image-orientation:none]"
          />
        ) : null}
      </div>
      <div className="flex min-w-0 flex-1 flex-col gap-1">
        <h3 className="text-headline font-semibold">{textes.titre}</h3>
        {children}
        <p className="text-small text-texte-2">{textes.emploi}</p>
        <div className="mt-2 flex flex-wrap gap-2">
          <Button variant="secondary" onClick={() => surEdition(genre)}>
            {id ? textes.remplacer : textes.ajouter}
          </Button>
          {id ? (
            <Button variant="ghost" onClick={() => surRetrait(genre)}>
              {textes.retirer}
            </Button>
          ) : null}
        </div>
      </div>
    </li>
  );
}

/** Contenu du fichier en base64 ; vide s'il est devenu illisible. */
function enBase64(fichier: File): Promise<string> {
  return new Promise((resoudre) => {
    const lecteur = new FileReader();
    lecteur.onloadend = () =>
      resoudre(String(lecteur.result ?? "").split(",")[1] ?? "");
    lecteur.readAsDataURL(fichier);
  });
}

type Envoi = {
  content_base64?: string;
  signatory_name?: string;
  signatory_title?: string;
};

function FormulaireImage({
  genre,
  signature,
  surFin,
}: {
  genre: Genre;
  signature: Ecole["signature"];
  surFin: () => void;
}) {
  const signer = genre === "signature";
  // Corriger un nom ne redemande pas l'image déjà enregistrée.
  const dejaSignee = signer && signature !== null;
  const schema = z.object({
    content_base64: z.custom<File | null>(
      (valeur) => dejaSignee || valeur instanceof File,
      "Choisissez une image.",
    ),
    signatory_name: signer
      ? texteRequis("Indiquez qui signe.", 120)
      : z.string(),
    signatory_title: signer
      ? texteRequis("Indiquez sa fonction.", 80)
      : z.string(),
  });
  const formulaire = useFormulaire({
    schema,
    valeurs: {
      content_base64: null,
      signatory_name: signature?.signatory_name ?? "",
      signatory_title: signature?.signatory_title ?? "",
    },
  });
  const enregistrer = useEcriture<Envoi, Ecole>({
    methode: "PUT",
    chemin: chemin(genre),
    invalide: ["/school"],
    succes: TEXTES[genre].enregistre,
    apresSucces: surFin,
  });
  async function envoyer({
    content_base64: fichier,
    ...signataire
  }: z.output<typeof schema>) {
    await enregistrer.mutateAsync({
      ...(fichier ? { content_base64: await enBase64(fichier) } : {}),
      ...(signer ? signataire : {}),
    });
  }
  return (
    <Formulaire formulaire={formulaire} surEnvoi={envoyer}>
      <Champ
        nom="content_base64"
        libelle="Image"
        facultatif={dejaSignee}
        aide={
          dejaSignee
            ? "Sans nouveau fichier, l'image actuelle est gardée."
            : signer
              ? "Une signature à l'encre noire sur papier blanc, cadrée au plus près."
              : "Il s'imprime sur 18 mm de haut : 400 pixels de côté suffisent."
        }
      >
        {({ value, onChange, disabled }) => {
          const fichier = value as unknown as File | "";
          return (
            <Televersement
              libelle="Choisir une image"
              types={["image/png", "image/jpeg"]}
              formats="PNG ou JPEG"
              tailleMax={TAILLE_MAX}
              fichiers={
                fichier
                  ? [
                      {
                        id: "image",
                        nom: fichier.name,
                        taille: fichier.size,
                        etat: "pret",
                      },
                    ]
                  : []
              }
              desactive={disabled || enregistrer.isPending}
              surDepot={([premier]) => onChange(premier ?? null)}
              surRetrait={() => onChange(null)}
            />
          );
        }}
      </Champ>
      {signer ? (
        <>
          <ChampTexte
            nom="signatory_name"
            libelle="Nom du signataire"
            maxLength={120}
          />
          <ChampTexte
            nom="signatory_title"
            libelle="Fonction"
            aide="Telle qu'elle s'imprime, par exemple « Préfet des études »."
            maxLength={80}
          />
        </>
      ) : null}
      <ActionsFormulaire
        libelle={TEXTES[genre].enregistrer}
        surAnnulation={surFin}
      />
    </Formulaire>
  );
}
