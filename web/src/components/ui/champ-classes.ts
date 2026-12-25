/** Contour, focus et erreur communs aux champs (direction artistique § 7). */
export const CLASSES_CONTOUR_CHAMP = [
  "rounded-md border border-bordure-champ bg-fond text-body text-texte-1 transition-[border-color,box-shadow] duration-150",
  "hover:border-texte-2 focus-visible:border-action focus-visible:shadow-[0_0_0_4px_var(--selection)] focus-visible:outline-2 focus-visible:-outline-offset-1",
  "disabled:cursor-not-allowed disabled:border-separateur disabled:bg-structure disabled:text-texte-2",
  "aria-invalid:border-danger aria-invalid:focus-visible:outline-danger",
].join(" ");

/** 44 px à la souris, 48 px au doigt. */
export const CLASSES_HAUTEUR_CHAMP = "h-12 md:h-11 pointer-coarse:h-12";
