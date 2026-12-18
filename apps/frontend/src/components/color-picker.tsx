import { Pipette } from "lucide-react";
import {
  useId,
  useRef,
  useState,
  type ComponentProps,
  type KeyboardEvent,
  type PointerEvent,
} from "react";
import { useTranslation } from "react-i18next";

import { Icons, Input, Popover, PopoverContent, PopoverTrigger } from "@wealthfolio/ui";

import { useEffectOnChange } from "@/hooks/use-effect-on-change";
import {
  hexToHsv,
  hexToRgb,
  hsvToHex,
  isLightColor,
  normalizeHex,
  rgbToHsv,
  SUGGESTED_COLORS,
  type Hsv,
  type Rgb,
} from "@/lib/color";
import { cn } from "@/lib/utils";

/** Shown, never emitted, while the value is missing or not a colour. */
const FALLBACK_HEX = "#a0abb0";

const HUE_GRADIENT =
  "linear-gradient(to right, #ff0000 0%, #ffff00 16.67%, #00ff00 33.33%, #00ffff 50%, #0000ff 66.67%, #ff00ff 83.33%, #ff0000 100%)";
const AREA_GRADIENT =
  "linear-gradient(to top, #000, transparent), linear-gradient(to right, #fff, transparent)";

const THUMB =
  "pointer-events-none absolute size-4 -translate-x-1/2 -translate-y-1/2 rounded-full border-2 border-white shadow-[0_0_0_1px_rgb(0_0_0/0.3),0_1px_3px_rgb(0_0_0/0.4)]";
const FIELD_LABEL = "text-muted-foreground text-2xs font-medium tracking-wide uppercase";
// The theme's field height (taller on touch screens), with smaller text to fit four fields.
const SMALL_INPUT = "px-1.5 text-xs md:text-xs tabular-nums";

const SIX_DIGIT_HEX = /^#?[0-9a-f]{6}$/i;
const CHANNEL = /^\d{1,3}$/;

type Field = "hex" | "r" | "g" | "b";
type Drafts = Record<Field, string>;

const draftsFor = (hex: string): Drafts => {
  const { r, g, b } = hexToRgb(hex) ?? { r: 0, g: 0, b: 0 };
  return { hex: hex.toUpperCase(), r: String(r), g: String(g), b: String(b) };
};

const clamp01 = (n: number) => Math.min(1, Math.max(0, n));

/** The page's eye dropper (Chromium and WebView2); absent elsewhere. */
interface EyeDropperApi {
  open: () => Promise<{ sRGBHex: string }>;
}
type EyeDropperWindow = Window & { EyeDropper?: new () => EyeDropperApi };

interface ColorPickerProps extends Omit<
  ComponentProps<"button">,
  "value" | "onChange" | "children" | "type"
> {
  value: string | undefined;
  /** Called with `#rrggbb` (lower case) each time the colour changes, live while dragging. */
  onChange: (color: string) => void;
  /** What the colour is for, read before its value by screen readers. Defaults to "Color". */
  label?: string;
  /** One-click tones under the picker; an empty list hides the row. */
  suggestions?: readonly string[];
}

/**
 * The app's colour control: a field showing the colour and its hex code, opening
 * a picker with a saturation × brightness area, a hue slider, hex and RGB fields,
 * an eye dropper where the web view has one, and a row of suggested tones.
 * Everything applies as it moves; Escape or a click outside closes it.
 * Drawn in the app, never the OS colour dialog (which opens outside the Tauri window).
 */
export function ColorPicker({
  value,
  onChange,
  label,
  suggestions = SUGGESTED_COLORS,
  className,
  disabled,
  ref,
  ...triggerProps
}: ColorPickerProps) {
  const { t } = useTranslation();
  const ids = useId();
  const [open, setOpen] = useState(false);
  const initialHex = normalizeHex(value) ?? FALLBACK_HEX;
  const [hsv, setHsv] = useState<Hsv>(() => hexToHsv(initialHex) ?? { h: 0, s: 0, v: 0.5 });
  const [drafts, setDrafts] = useState<Drafts>(() => draftsFor(initialHex));
  const areaRef = useRef<HTMLDivElement>(null);
  const hueRef = useRef<HTMLDivElement>(null);

  const current = hsvToHex(hsv);
  const valueHex = normalizeHex(value);

  // A colour set from outside (a form reset, another record) moves the picker;
  // our own changes come back equal and leave the hue where it was, even on greys.
  useEffectOnChange(() => {
    if (!valueHex || valueHex === current) return;
    const next = hexToHsv(valueHex);
    if (!next) return;
    setHsv(next);
    setDrafts(draftsFor(valueHex));
    // Only a new value from outside counts; the picker moving on its own must not re-run this.
    // oxlint-disable-next-line react/exhaustive-deps
  }, [valueHex]);

  /** Moves the picker to `next`, keeping the text of the field being typed in. */
  const apply = (next: Hsv, typedIn?: Field) => {
    setHsv(next);
    const hex = hsvToHex(next);
    setDrafts((previous) => {
      const fresh = draftsFor(hex);
      return typedIn ? { ...fresh, [typedIn]: previous[typedIn] } : fresh;
    });
    if (hex !== valueHex) onChange(hex);
  };

  const applyHex = (hex: string, typedIn?: Field) => {
    const next = hexToHsv(hex);
    if (next) apply(next, typedIn);
  };

  const applyRgb = (rgb: Rgb, typedIn?: Field) => apply(rgbToHsv(rgb), typedIn);

  // Saturation × brightness area -------------------------------------------------
  const pickInArea = (event: PointerEvent<HTMLDivElement>) => {
    const rect = areaRef.current?.getBoundingClientRect();
    if (!rect || rect.width === 0 || rect.height === 0) return;
    apply({
      h: hsv.h,
      s: clamp01((event.clientX - rect.left) / rect.width),
      v: 1 - clamp01((event.clientY - rect.top) / rect.height),
    });
  };

  const onAreaKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? 0.1 : 0.01;
    const moves: Record<string, [number, number]> = {
      ArrowLeft: [-step, 0],
      ArrowRight: [step, 0],
      ArrowUp: [0, step],
      ArrowDown: [0, -step],
    };
    const move = moves[event.key];
    if (!move) return;
    event.preventDefault();
    apply({ h: hsv.h, s: clamp01(hsv.s + move[0]), v: clamp01(hsv.v + move[1]) });
  };

  // Hue slider ----------------------------------------------------------------------
  const pickHue = (event: PointerEvent<HTMLDivElement>) => {
    const rect = hueRef.current?.getBoundingClientRect();
    if (!rect || rect.width === 0) return;
    apply({ ...hsv, h: Math.min(359, clamp01((event.clientX - rect.left) / rect.width) * 360) });
  };

  const onHueKeyDown = (event: KeyboardEvent<HTMLDivElement>) => {
    const step = event.shiftKey ? 10 : 1;
    let h: number | null = null;
    if (event.key === "ArrowLeft" || event.key === "ArrowDown") h = Math.max(0, hsv.h - step);
    else if (event.key === "ArrowRight" || event.key === "ArrowUp") h = Math.min(359, hsv.h + step);
    else if (event.key === "Home") h = 0;
    else if (event.key === "End") h = 359;
    if (h === null) return;
    event.preventDefault();
    apply({ ...hsv, h });
  };

  const dragHandlers = (pick: (event: PointerEvent<HTMLDivElement>) => void) => ({
    onPointerDown: (event: PointerEvent<HTMLDivElement>) => {
      if (event.button !== 0) return;
      event.currentTarget.setPointerCapture?.(event.pointerId);
      event.currentTarget.focus();
      pick(event);
    },
    onPointerMove: (event: PointerEvent<HTMLDivElement>) => {
      if (event.currentTarget.hasPointerCapture?.(event.pointerId)) pick(event);
    },
  });

  // Hex and RGB fields ----------------------------------------------------------------
  const rgb = hexToRgb(current) ?? { r: 0, g: 0, b: 0 };

  const onHexChange = (text: string) => {
    setDrafts((previous) => ({ ...previous, hex: text }));
    // A full six-digit code applies at once; a short one waits for Enter or leaving the field.
    if (SIX_DIGIT_HEX.test(text.trim())) applyHex(text, "hex");
  };

  const commitHex = () => {
    const hex = normalizeHex(drafts.hex);
    if (hex) applyHex(hex);
    else setDrafts(draftsFor(current));
  };

  const onChannelChange = (channel: "r" | "g" | "b", text: string) => {
    setDrafts((previous) => ({ ...previous, [channel]: text }));
    const trimmed = text.trim();
    if (CHANNEL.test(trimmed) && Number(trimmed) <= 255) {
      applyRgb({ ...rgb, [channel]: Number(trimmed) }, channel);
    }
  };

  const onChannelKeyDown = (channel: "r" | "g" | "b", event: KeyboardEvent<HTMLInputElement>) => {
    if (event.key === "Enter") {
      event.preventDefault();
      setDrafts(draftsFor(current));
      return;
    }
    if (event.key !== "ArrowUp" && event.key !== "ArrowDown") return;
    event.preventDefault();
    const step = (event.shiftKey ? 10 : 1) * (event.key === "ArrowUp" ? 1 : -1);
    applyRgb({ ...rgb, [channel]: Math.min(255, Math.max(0, rgb[channel] + step)) });
  };

  // Eye dropper ---------------------------------------------------------------------
  const EyeDropper =
    typeof window === "undefined" ? undefined : (window as EyeDropperWindow).EyeDropper;
  const pickFromScreen = async () => {
    if (!EyeDropper) return;
    try {
      const { sRGBHex } = await new EyeDropper().open();
      const hex = normalizeHex(sRGBHex);
      if (hex) applyHex(hex);
    } catch {
      // Cancelled with Escape: nothing to do.
    }
  };

  const shownHex = (valueHex ?? FALLBACK_HEX).toUpperCase();
  const fieldLabel = label ?? t("common:color_picker_label");
  const channels = [
    { key: "r", short: t("common:color_picker_red_short"), name: t("common:color_picker_red") },
    { key: "g", short: t("common:color_picker_green_short"), name: t("common:color_picker_green") },
    { key: "b", short: t("common:color_picker_blue_short"), name: t("common:color_picker_blue") },
  ] as const;

  return (
    <Popover
      open={open}
      onOpenChange={(next) => {
        // Opening starts from the colour as it is, not from a half-typed field.
        if (next) setDrafts(draftsFor(current));
        setOpen(next);
      }}
    >
      <PopoverTrigger
        disabled={disabled}
        render={
          <button
            type="button"
            ref={ref}
            {...triggerProps}
            aria-label={t("common:color_picker_trigger", { label: fieldLabel, color: shownHex })}
            className={cn(
              "border-(color:--field-border) bg-input-bg dark:bg-input/30 h-input-height shadow-(--field-shadow) rounded-(--control-radius) flex w-40 items-center gap-2 border ps-2 pe-2.5 text-sm outline-none transition-colors",
              "hover:bg-accent/50 focus-visible:outline-solid focus-visible:outline-ring focus-visible:outline-2 focus-visible:outline-offset-2",
              "aria-invalid:border-destructive disabled:cursor-not-allowed disabled:opacity-50",
              className,
            )}
          />
        }
      >
        <span
          aria-hidden
          className="size-5 shrink-0 rounded-full ring-1 ring-black/10 ring-inset dark:ring-white/15"
          style={{ backgroundColor: valueHex ?? FALLBACK_HEX }}
        />
        <span aria-hidden className="font-mono text-xs tracking-wide">
          {shownHex}
        </span>
        <Icons.ChevronDown aria-hidden className="text-muted-foreground ms-auto size-4 shrink-0" />
      </PopoverTrigger>
      <PopoverContent className="w-68 space-y-3 p-3" align="start">
        <div
          ref={areaRef}
          dir="ltr"
          role="slider"
          tabIndex={0}
          aria-label={t("common:color_picker_area")}
          aria-valuemin={0}
          aria-valuemax={100}
          aria-valuenow={Math.round(hsv.s * 100)}
          aria-valuetext={t("common:color_picker_area_value", {
            saturation: Math.round(hsv.s * 100),
            brightness: Math.round(hsv.v * 100),
          })}
          onKeyDown={onAreaKeyDown}
          {...dragHandlers(pickInArea)}
          className="focus-visible:outline-ring relative h-36 w-full cursor-crosshair touch-none rounded-md outline-none focus-visible:outline-2 focus-visible:outline-offset-2"
          style={{
            backgroundColor: hsvToHex({ h: hsv.h, s: 1, v: 1 }),
            backgroundImage: AREA_GRADIENT,
          }}
        >
          <span
            className={THUMB}
            style={{
              left: `${hsv.s * 100}%`,
              top: `${(1 - hsv.v) * 100}%`,
              backgroundColor: current,
            }}
          />
        </div>

        <div className="flex items-center gap-2">
          {EyeDropper && (
            <button
              type="button"
              onClick={pickFromScreen}
              aria-label={t("common:color_picker_eyedropper")}
              title={t("common:color_picker_eyedropper")}
              className="text-muted-foreground hover:text-foreground hover:bg-accent focus-visible:outline-ring flex size-7 shrink-0 items-center justify-center rounded-md transition-colors outline-none focus-visible:outline-2"
            >
              <Pipette className="size-4" />
            </button>
          )}
          <div
            ref={hueRef}
            dir="ltr"
            role="slider"
            tabIndex={0}
            aria-label={t("common:color_picker_hue")}
            aria-valuemin={0}
            aria-valuemax={359}
            aria-valuenow={Math.round(hsv.h)}
            aria-valuetext={t("common:color_picker_hue_value", { hue: Math.round(hsv.h) })}
            onKeyDown={onHueKeyDown}
            {...dragHandlers(pickHue)}
            className="focus-visible:outline-ring relative mx-2 h-3 flex-1 cursor-pointer touch-none rounded-full outline-none focus-visible:outline-2 focus-visible:outline-offset-4"
            style={{ backgroundImage: HUE_GRADIENT }}
          >
            <span
              className={cn(THUMB, "top-1/2")}
              style={{
                left: `${(hsv.h / 360) * 100}%`,
                backgroundColor: hsvToHex({ h: hsv.h, s: 1, v: 1 }),
              }}
            />
          </div>
        </div>

        <div className="grid grid-cols-[1fr_repeat(3,2.75rem)] gap-1.5">
          <label className="min-w-0 space-y-1">
            <span className={cn(FIELD_LABEL, "block")}>{t("common:color_picker_hex")}</span>
            <Input
              value={drafts.hex}
              onChange={(event) => onHexChange(event.target.value)}
              onBlur={commitHex}
              onKeyDown={(event) => {
                if (event.key === "Enter") {
                  event.preventDefault();
                  commitHex();
                  setOpen(false);
                }
              }}
              placeholder="#A0ABB0"
              maxLength={7}
              spellCheck={false}
              autoComplete="off"
              dir="ltr"
              className={cn(SMALL_INPUT, "font-mono uppercase")}
            />
          </label>
          {channels.map((channel) => (
            <label key={channel.key} className="space-y-1">
              <span aria-hidden className={cn(FIELD_LABEL, "block text-center")}>
                {channel.short}
              </span>
              <Input
                aria-label={channel.name}
                inputMode="numeric"
                value={drafts[channel.key]}
                onChange={(event) => onChannelChange(channel.key, event.target.value)}
                onBlur={() => setDrafts(draftsFor(current))}
                onKeyDown={(event) => onChannelKeyDown(channel.key, event)}
                maxLength={3}
                autoComplete="off"
                dir="ltr"
                className={cn(SMALL_INPUT, "text-center")}
              />
            </label>
          ))}
        </div>

        {suggestions.length > 0 && (
          <div className="border-border/60 space-y-2 border-t pt-3">
            <div id={`${ids}-suggestions`} className={FIELD_LABEL}>
              {t("common:color_picker_suggestions")}
            </div>
            <div
              role="group"
              aria-labelledby={`${ids}-suggestions`}
              className="flex flex-wrap justify-between gap-y-2"
            >
              {suggestions.map((color) => {
                const hex = normalizeHex(color);
                if (!hex) return null;
                const selected = hex === current;
                return (
                  <button
                    key={hex}
                    type="button"
                    aria-label={t("common:color_picker_use", { color: hex.toUpperCase() })}
                    aria-pressed={selected}
                    title={hex.toUpperCase()}
                    onClick={() => applyHex(hex)}
                    className="focus-visible:outline-ring flex size-5 items-center justify-center rounded-full ring-1 ring-black/10 transition-transform outline-none ring-inset hover:scale-115 focus-visible:outline-2 focus-visible:outline-offset-2 dark:ring-white/15 pointer-coarse:size-8"
                    style={{ backgroundColor: hex }}
                  >
                    {selected && (
                      <Icons.Check
                        aria-hidden
                        className={cn("size-3", isLightColor(hex) ? "text-black/75" : "text-white")}
                        strokeWidth={3}
                      />
                    )}
                  </button>
                );
              })}
            </div>
          </div>
        )}
      </PopoverContent>
    </Popover>
  );
}
