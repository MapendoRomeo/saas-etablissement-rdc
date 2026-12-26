export type NotificationRecue = {
  id: string;
  notification_type: string;
  type_label: string;
  category: string;
  title: string;
  body: string;
  link: string | null;
  read_at: string | null;
  created_at: string;
};

export type Canal = "in_app" | "email" | "push";

export type PreferenceType = {
  notification_type: string;
  label: string;
  description: string;
  category: string;
  mandatory: boolean;
  locked_channels: Canal[];
  in_app: boolean;
  email: boolean;
  push: boolean;
};

export type Preferences = {
  items: PreferenceType[];
  categories: { code: string; label: string }[];
  /** Canaux en service ; un canal absent ne se règle pas. */
  channels: Record<Canal, boolean>;
  /** Téléphones servis : l'un des fournisseurs peut être en service sans l'autre. */
  push_platforms: ("android" | "ios")[];
};

export type CiblesAnnonce = {
  classes: { id: string; display_name: string }[];
  roles: { code: string; name: string; with_classes: boolean }[];
  /** Faux pour un rôle limité à certaines classes. */
  whole_school: boolean;
};

export type SaisieAnnonce = {
  title: string;
  body: string;
  class_ids: string[];
  roles: string[];
};

export type Annonce = {
  id: string;
  title: string;
  body: string;
  link: string | null;
  classes: { id: string; display_name: string }[];
  roles: { code: string; name: string }[];
  recipient_count: number;
  author: { user_id: string; label: string | null };
  created_at: string;
};
