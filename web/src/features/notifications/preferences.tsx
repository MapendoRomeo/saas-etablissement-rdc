"use client";

import { Alerte } from "@/components/patterns/alerte";
import { EtatLecture } from "@/components/patterns/etat-lecture";
import { SectionPage } from "@/components/patterns/page";
import { Switch } from "@/components/ui/switch";
import { useEcriture, useLecture } from "@/lib/api/requetes";
import type { Canal, PreferenceType, Preferences } from "./types";

const CHEMIN = "/notifications/preferences";

const CANAUX: { canal: Canal; libelle: string }[] = [
  { canal: "in_app", libelle: "Application" },
  { canal: "email", libelle: "E-mail" },
  { canal: "push", libelle: "Téléphone" },
];

type Reglage = { notification_type: string } & Partial<Record<Canal, boolean>>;

/**
 * Réglages par type et par canal, enregistrés dès qu'on les change. Un canal
 * qui n'est pas en service n'est pas proposé.
 */
export function PreferencesNotifications() {
  const lecture = useLecture<Preferences>(CHEMIN);
  const enregistrer = useEcriture<Reglage, Preferences>({
    methode: "PUT",
    chemin: CHEMIN,
    corps: (reglage) => ({ items: [reglage] }),
    invalide: [CHEMIN],
  });

  return (
    <EtatLecture
      lecture={lecture}
      titreErreur="Vos préférences n'ont pas pu être chargées."
    >
      {({ items, categories, channels, push_platforms }) => {
        const canaux = CANAUX.filter(({ canal }) => channels[canal]);
        const absents = [
          ...(channels.email ? [] : ["par e-mail"]),
          ...(channels.push ? [] : ["sur téléphone"]),
        ];
        // L'interrupteur suit le choix pendant l'envoi, puis l'état du serveur.
        const enAttente = enregistrer.isPending
          ? enregistrer.variables
          : undefined;
        const valeur = (type: PreferenceType, canal: Canal) =>
          (enAttente?.notification_type === type.notification_type
            ? enAttente[canal]
            : undefined) ?? type[canal];
        // Sans dépôt dans l'application, l'e-mail et le téléphone n'ont rien à envoyer.
        const muet = (type: PreferenceType, canal: Canal) =>
          canal !== "in_app" && !valeur(type, "in_app");
        return (
          <div className="flex max-w-4xl flex-col gap-8">
            {enregistrer.error ? (
              <Alerte
                ton="danger"
                titre="Le réglage n'a pas été enregistré."
              >
                {enregistrer.error.message}
              </Alerte>
            ) : null}
            {absents.length > 0 ? (
              <p className="text-small text-texte-2">
                Les messages {absents.join(" et ")} ne sont pas encore en
                service.
              </p>
            ) : null}
            {push_platforms.length === 1 ? (
              <p className="text-small text-texte-2">
                Sur téléphone, les messages n&apos;arrivent pour l&apos;instant
                que sur {push_platforms[0] === "ios" ? "iPhone" : "Android"}.
              </p>
            ) : null}
            {canaux.length > 1 ? (
              <p className="text-small text-texte-2">
                Couper « Application » coupe aussi les autres canaux.
              </p>
            ) : null}
            {categories.map((categorie) => {
              const types = items.filter(
                (type) => type.category === categorie.code,
              );
              if (types.length === 0) return null;
              return (
                <SectionPage key={categorie.code} titre={categorie.label}>
                  <ul className="flex flex-col">
                    {types.map((type) => (
                      <li
                        key={type.notification_type}
                        className="flex flex-wrap items-center justify-between gap-x-6 gap-y-2 border-b border-separateur py-3 last:border-b-0"
                      >
                        <div className="flex min-w-0 flex-1 basis-60 flex-col">
                          <span className="text-small font-medium">
                            {type.label}
                          </span>
                          <span className="text-caption text-texte-2">
                            {type.description}
                          </span>
                        </div>
                        <div className="flex gap-6">
                          {canaux.map(({ canal, libelle }) => (
                            <ReglageCanal
                              key={canal}
                              type={type}
                              libelle={libelle}
                              impose={type.locked_channels.includes(canal)}
                              actif={valeur(type, canal) && !muet(type, canal)}
                              desactive={
                                enregistrer.isPending || muet(type, canal)
                              }
                              surChangement={(actif) =>
                                enregistrer.mutate({
                                  notification_type: type.notification_type,
                                  [canal]: actif,
                                })
                              }
                            />
                          ))}
                        </div>
                      </li>
                    ))}
                  </ul>
                </SectionPage>
              );
            })}
          </div>
        );
      }}
    </EtatLecture>
  );
}

function ReglageCanal({
  type,
  libelle,
  impose,
  actif,
  desactive,
  surChangement,
}: {
  type: PreferenceType;
  libelle: string;
  impose: boolean;
  actif: boolean;
  desactive: boolean;
  surChangement: (actif: boolean) => void;
}) {
  return (
    <div className="flex w-24 flex-col gap-1">
      <span aria-hidden="true" className="text-caption text-texte-2">
        {libelle}
      </span>
      {impose ? (
        <span className="flex h-6 items-center text-small text-texte-2">
          <span className="sr-only">{libelle} : </span>
          Toujours
        </span>
      ) : (
        <Switch
          aria-label={`${type.label} : ${libelle}`}
          checked={actif}
          disabled={desactive}
          onCheckedChange={surChangement}
        />
      )}
    </div>
  );
}
