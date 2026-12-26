import type {
  Annonce,
  CiblesAnnonce,
  NotificationRecue,
  Preferences,
} from "@/features/notifications/types";

export function notification(
  partiel: Partial<NotificationRecue> = {},
): NotificationRecue {
  return {
    id: "n-1",
    notification_type: "reportcard.published",
    type_label: "Bulletin publié",
    category: "grades",
    title: "Bulletin de la période 1",
    body: "Le bulletin de Ruth est disponible.",
    link: "/famille/e-1?onglet=bulletins",
    read_at: null,
    created_at: "2026-12-20T08:30:00Z",
    ...partiel,
  };
}

export const boite = (
  items: NotificationRecue[],
  total = items.length,
  unread = items.filter((n) => !n.read_at).length,
) => ({ corps: { items, page: 1, page_size: 25, total, unread } });

export function preferences(partiel: Partial<Preferences> = {}): Preferences {
  return {
    items: [
      {
        notification_type: "account.security",
        label: "Sécurité du compte",
        description: "Mot de passe ou double authentification modifiés.",
        category: "account",
        mandatory: true,
        locked_channels: ["in_app", "email"],
        in_app: true,
        email: true,
        push: true,
      },
      {
        notification_type: "attendance.late",
        label: "Retard d'un élève",
        description: "Un retard est enregistré à l'appel.",
        category: "attendance",
        mandatory: false,
        locked_channels: [],
        in_app: true,
        email: false,
        push: true,
      },
    ],
    categories: [
      { code: "account", label: "Compte et sécurité" },
      { code: "attendance", label: "Présences" },
      { code: "finance", label: "Finances" },
    ],
    channels: { in_app: true, email: true, push: false },
    push_platforms: [],
    ...partiel,
  };
}

export const CIBLES: CiblesAnnonce = {
  classes: [
    { id: "c-a", display_name: "1re Électronique A" },
    { id: "c-b", display_name: "1re Électronique B" },
  ],
  roles: [
    { code: "COMPTABLE", name: "Comptable", with_classes: false },
    { code: "PARENT", name: "Parent / Tuteur", with_classes: true },
  ],
  whole_school: true,
};

export const ANNONCE: Annonce = {
  id: "a-1",
  title: "Réunion des parents",
  body: "Samedi à 9 h.",
  link: null,
  classes: [{ id: "c-a", display_name: "1re Électronique A" }],
  roles: [],
  recipient_count: 42,
  author: { user_id: "u-1", label: "Jean Mukendi" },
  created_at: "2026-12-20T08:30:00Z",
};
