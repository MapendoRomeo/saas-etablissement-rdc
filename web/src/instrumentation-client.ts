import { config } from "zod/v4/core";

/* La politique de sécurité interdit d'évaluer du code. Zod l'essaie pour aller plus
 * vite, puis s'en passe : sans ce réglage, chaque page signalerait une violation. */
config({ jitless: true });
