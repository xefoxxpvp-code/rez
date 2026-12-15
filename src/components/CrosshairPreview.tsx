import { useCrosshairPreview } from "../lib/crosshair";
import type { Crosshair } from "../lib/types";

interface Props {
  crosshair: Crosshair | null;
  /** Tailwind size classes of the scene. */
  className?: string;
  debounceMs?: number;
}

/**
 * The crosshair over a dim game-like scene. The image is drawn by the Rust renderer at 2x and
 * shown one image pixel per screen pixel (whatever the Windows display scaling), so it is never
 * resampled; a crosshair too big for the box is scaled down smoothly.
 */
export default function CrosshairPreview({ crosshair, className = "h-16 w-16", debounceMs = 0 }: Props) {
  const url = useCrosshairPreview(crosshair, debounceMs);
  return (
    <div
      className={`relative flex shrink-0 items-center justify-center overflow-hidden rounded-[14px] ${className}`}
      style={{
        background:
          "radial-gradient(circle at 50% 45%, #3a4150 0%, #20242c 55%, #121418 100%), linear-gradient(#000, #000)",
      }}
    >
      <span aria-hidden="true" className="absolute inset-x-0 top-[58%] h-px bg-white/5" />
      {url ? <img srcSet={`${url} ${window.devicePixelRatio}x`} alt="" className="relative max-h-full max-w-full object-contain" /> : null}
    </div>
  );
}
