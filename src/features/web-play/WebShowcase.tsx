// The web build's first impression: real gameplay of the best games in the
// list, one after the other, beside a big "Jogar agora". The clips were
// recorded from the games themselves (public/play/showcase/, see
// docs/PLAY_WEB.md). With reduced motion the stills stay and nothing plays.
import { useEffect, useMemo, useRef, useState } from "react";
import { Info, Play } from "lucide-react";
import { platformById } from "../../db/platforms";
import type { LibraryGame } from "../../types";
import { t } from "../../i18n";
import { webCredits } from "./library";
import "./WebShowcase.css";

/** Game ids with a clip in public/play/showcase/, in the order they play. */
export const SHOWCASE = [
  "tobutobugirldeluxe",
  "apotris",
  "solar-guard",
  "minicraft-gba",
  "attack-on-voxelburg",
];

/** A list game's id is "web:" and its id in games.json. */
const clip = (itemId: string, ext: "mp4" | "webp") =>
  `${import.meta.env.BASE_URL}play/showcase/${itemId.replace(/^web:/, "")}.${ext}`;

const reducedMotion = () =>
  typeof matchMedia === "function" &&
  (matchMedia("(prefers-reduced-motion: reduce)").matches ||
    document.documentElement.dataset.animations === "false");

export function WebShowcase({
  library,
  onPlay,
  onDetails,
}: {
  library: LibraryGame[];
  onPlay: (entry: LibraryGame) => void;
  onDetails: (entry: LibraryGame) => void;
}) {
  // A list from VITE_PLAY_CATALOG_URL may not have these games; then the
  // Home keeps its plain banner.
  const entries = useMemo(
    () =>
      SHOWCASE.map((id) =>
        library.find((x) => x.item.id === `web:${id}`),
      ).filter((x): x is LibraryGame => Boolean(x)),
    [library],
  );
  const [index, setIndex] = useState(0);
  const [progress, setProgress] = useState(0);
  const [still] = useState(reducedMotion);
  const video = useRef<HTMLVideoElement>(null);
  const root = useRef<HTMLElement>(null);
  const current = entries[index % Math.max(entries.length, 1)];

  // Plays only while the banner is on screen and the tab is visible.
  useEffect(() => {
    const element = root.current;
    const player = video.current;
    if (!element || !player || still) return;
    let visible = true;
    const sync = () => {
      if (visible && !document.hidden) void player.play().catch(() => {});
      else player.pause();
    };
    const observer = new IntersectionObserver(([entry]) => {
      visible = entry.isIntersecting;
      sync();
    });
    observer.observe(element);
    document.addEventListener("visibilitychange", sync);
    return () => {
      observer.disconnect();
      document.removeEventListener("visibilitychange", sync);
    };
  }, [still, current?.item.id]);

  if (!current) return null;
  const { game } = current;
  const platform = platformById(game.platformId);
  const credits = webCredits(current.item.id);
  const next = () => {
    setProgress(0);
    setIndex((i) => (i + 1) % entries.length);
  };

  return (
    <section
      className="showcase"
      ref={root}
      aria-roledescription={t("vitrine")}
      aria-label={t("Jogos em destaque")}
    >
      <div className="showcase-ambient" aria-hidden="true">
        {entries.map((entry, i) => (
          <img
            key={entry.item.id}
            src={clip(entry.item.id, "webp")}
            alt=""
            className={i === index ? "active" : ""}
            decoding="async"
          />
        ))}
      </div>
      <div className="showcase-inner">
        <div className="showcase-copy" key={current.item.id}>
          <small className="showcase-tag">
            <span className="showcase-live" aria-hidden="true" />
            {t("Em destaque")} · {platform?.shortName ?? game.platformId}
          </small>
          <h2>{game.title}</h2>
          <p>
            {game.description ||
              t(
                "Feito por fãs e liberado pelos autores para todo mundo jogar.",
              )}
          </p>
          <span className="showcase-meta">
            {[game.genre, game.developer, credits?.license]
              .filter(Boolean)
              .join(" · ")}
          </span>
          <div className="showcase-actions">
            <button
              className="button primary showcase-play"
              onClick={() => onPlay(current)}
            >
              <Play size={18} fill="currentColor" /> {t("Jogar agora")}
            </button>
            <button
              className="button showcase-details"
              onClick={() => onDetails(current)}
            >
              <Info size={16} /> {t("Detalhes")}
            </button>
          </div>
          <p className="showcase-note">
            {t("Grátis, no navegador. Sem instalar e sem criar conta.")}
          </p>
        </div>
        <button
          className="showcase-screen"
          onClick={() => onPlay(current)}
          aria-label={t("Jogar {title}", { title: game.title })}
          data-tall={game.platformId === "gb" || game.platformId === "gbc"}
        >
          {still ? (
            <img src={clip(current.item.id, "webp")} alt="" />
          ) : (
            <video
              key={current.item.id}
              ref={video}
              src={clip(current.item.id, "mp4")}
              poster={clip(current.item.id, "webp")}
              autoPlay
              muted
              playsInline
              preload="auto"
              disablePictureInPicture
              aria-hidden="true"
              onTimeUpdate={(event) => {
                const { currentTime, duration } = event.currentTarget;
                if (duration) setProgress(currentTime / duration);
              }}
              onEnded={next}
              onError={next}
            />
          )}
          <span className="showcase-screen-hint" aria-hidden="true">
            <Play size={22} fill="currentColor" />
          </span>
        </button>
      </div>
      {entries.length > 1 && (
        <div className="showcase-steps" role="tablist">
          {entries.map((entry, i) => (
            <button
              key={entry.item.id}
              role="tab"
              aria-selected={i === index}
              aria-label={entry.game.title}
              title={entry.game.title}
              onClick={() => {
                setProgress(0);
                setIndex(i);
              }}
            >
              <i
                style={{
                  transform: `scaleX(${i < index ? 1 : i === index ? (still ? 1 : progress) : 0})`,
                }}
              />
            </button>
          ))}
        </div>
      )}
    </section>
  );
}
