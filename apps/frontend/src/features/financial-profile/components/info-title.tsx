import { Button, CardTitle, Icons } from "@wealthfolio/ui";
import { Popover, PopoverContent, PopoverTrigger } from "@wealthfolio/ui/components/ui/popover";
import type { ReactNode } from "react";
import { useTranslation } from "react-i18next";

/** A card title with its explanation one click away, in the Overview's card style. */
export function InfoTitle({ title, children }: { title: string; children: ReactNode }) {
  return (
    <div className="flex items-center gap-1.5">
      <CardTitle className="text-muted-foreground text-sm font-medium tracking-wider uppercase">
        {title}
      </CardTitle>
      <InfoPopover label={title}>{children}</InfoPopover>
    </div>
  );
}

/** An (i) button opening an explanation, which may hold links. */
export function InfoPopover({ label, children }: { label: string; children: ReactNode }) {
  const { t } = useTranslation();
  return (
    <Popover>
      <PopoverTrigger
        render={
          <Button
            variant="ghost"
            size="icon"
            className="text-muted-foreground/60 hover:text-foreground h-6 w-6 shrink-0 rounded-full p-0"
            aria-label={t("common:component.more_info_about", { label })}
          />
        }
      >
        <Icons.Info className="h-3.5 w-3.5" aria-hidden="true" />
      </PopoverTrigger>
      <PopoverContent className="w-72 space-y-2 text-xs leading-snug" side="top" align="start">
        {children}
      </PopoverContent>
    </Popover>
  );
}
