import { cloneElement, isValidElement, type ReactNode } from "react";
import { CircleAlert } from "lucide-react";
import { cn } from "@/lib/utils";

/** Attributs ARIA/HTML transmis au contrôle de formulaire par `FormField`. */
export type FieldControlProps = {
  id: string;
  "aria-invalid"?: true;
  "aria-describedby"?: string;
  "aria-required"?: true;
};

export type FormFieldProps = {
  /** Identifiant du contrôle : sert de clé au label, à l'aide et à l'erreur. */
  id: string;
  /** Libellé persistant affiché au-dessus du champ (jamais un placeholder). */
  label: ReactNode;
  /** Aide facultative, masquée dès qu'une erreur est affichée. */
  help?: ReactNode;
  /** Message d'erreur français, lié au champ par `aria-describedby`. */
  error?: ReactNode;
  /** Pose `aria-required` sur le contrôle ; l'obligatoire est la norme. */
  required?: boolean;
  /** Ajoute « (facultatif) » au libellé. */
  optional?: boolean;
  /** Compteur de longueur (ex. « 12/255 »). */
  counter?: ReactNode;
  /**
   * Le contrôle est un groupe (boutons radio) qui porte lui-même son nom : un
   * `<label for>` n'aurait aucun champ à désigner.
   */
  group?: boolean;
  className?: string;
  /**
   * Contrôle du champ : un élément (qui reçoit automatiquement `id`,
   * `aria-invalid`, `aria-describedby`, `aria-required`) ou une fonction
   * recevant ces mêmes attributs.
   */
  children: ReactNode | ((controlProps: FieldControlProps) => ReactNode);
};

/**
 * Structure obligatoire d'un champ (guide frontend § B.3, UX § 9.6, § 10.2) :
 * label au-dessus, aide facultative, erreur sous le champ liée par
 * `aria-describedby` avec icône, compteur éventuel.
 */
export function FormField({
  id,
  label,
  help,
  error,
  required = false,
  optional = false,
  counter,
  group = false,
  className,
  children,
}: FormFieldProps) {
  const errorId = error ? `${id}-error` : undefined;
  const helpId = help && !error ? `${id}-help` : undefined;
  const counterId = counter ? `${id}-counter` : undefined;
  const describedBy =
    [errorId, helpId, counterId].filter(Boolean).join(" ") || undefined;

  const controlProps: FieldControlProps = {
    id,
    "aria-invalid": error ? true : undefined,
    "aria-describedby": describedBy,
    "aria-required": required ? true : undefined,
  };

  let control: ReactNode;
  if (typeof children === "function") {
    control = children(controlProps);
  } else if (isValidElement<Partial<FieldControlProps>>(children)) {
    const childProps = children.props;
    const childDescribedBy =
      [childProps["aria-describedby"], describedBy].filter(Boolean).join(" ") ||
      undefined;
    control = cloneElement(children, {
      id: childProps.id ?? controlProps.id,
      "aria-invalid": childProps["aria-invalid"] ?? controlProps["aria-invalid"],
      "aria-describedby": childDescribedBy,
      "aria-required": childProps["aria-required"] ?? controlProps["aria-required"],
    });
  } else {
    control = children;
  }

  const hasFooter = Boolean(error || help || counter);
  const libelle = (
    <>
      {label}
      {optional ? (
        <span className="font-normal text-texte-2"> (facultatif)</span>
      ) : null}
    </>
  );

  return (
    <div className={cn("flex flex-col gap-1.5", className)}>
      {group ? (
        <span className="text-small font-semibold text-texte-1">{libelle}</span>
      ) : (
        <label htmlFor={id} className="text-small font-semibold text-texte-1">
          {libelle}
        </label>
      )}

      {control}

      {hasFooter ? (
        <div className="flex items-start justify-between gap-2">
          <div className="flex flex-col gap-1">
            {error ? (
              <p
                id={errorId}
                role="alert"
                className="flex items-start gap-1.5 text-caption text-danger"
              >
                <CircleAlert
                  aria-hidden="true"
                  className="mt-px size-4 shrink-0"
                />
                <span>{error}</span>
              </p>
            ) : help ? (
              <p id={helpId} className="text-caption text-texte-2">
                {help}
              </p>
            ) : null}
          </div>
          {counter ? (
            <span id={counterId} className="text-caption text-texte-2">
              {counter}
            </span>
          ) : null}
        </div>
      ) : null}
    </div>
  );
}
