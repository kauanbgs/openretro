import { useEffect, useState, type CSSProperties } from "react";
import { Check, Copy, Download, Gamepad2, LockKeyhole } from "lucide-react";
import partyUrl from "../../../src-tauri/src/remote_play/party-url.txt?raw";
import { avatarArt } from "../../../shared/accountAvatarArt";
import { USERNAME_PATTERN, safeLook } from "../../../shared/profileCosmetics";
import { language, t } from "../i18n";
import { LanguagePicker } from "../LanguagePicker";

interface RecentGame {
  title: string;
  console: string;
  cover: string | null;
  lastPlayedAt: number;
  playSeconds: number;
}
interface PublicProfile {
  username: string;
  displayName: string;
  friendCode: string;
  avatar: number;
  bio: string | null;
  theme: string;
  banner: string;
  /** The player's own pictures (/media/<key>), shown instead of the presets. */
  avatarImage: string | null;
  bannerImage: string | null;
  backgroundImage: string | null;
  createdAt: number;
  historyVisible: boolean;
  recentGames: RecentGame[];
}
type State =
  | { kind: "loading" }
  | { kind: "missing" }
  | { kind: "error" }
  | { kind: "ready"; profile: PublicProfile };

/** The account server; a local one in development (VITE_SOCIAL_URL). */
const API = (import.meta.env.VITE_SOCIAL_URL || partyUrl)
  .trim()
  .replace(/\/$/, "");
const locale =
  language === "pt-BR" ? "pt-BR" : language === "es" ? "es" : "en-US";

/** The username in /profile/<username>, or null for any other path. */
export function usernameFromPath(pathname: string) {
  const match = /^\/profile\/([^/]+)\/?$/.exec(pathname);
  if (!match) return null;
  try {
    const name = decodeURIComponent(match[1]).toLowerCase();
    return USERNAME_PATTERN.test(name) ? name : null;
  } catch {
    return null;
  }
}

/** The full address of a picture the account service sent as /media/<key>. */
const media = (path: string | null | undefined) =>
  path && /^\/media\/[0-9a-f]{32}$/.test(path) ? API + path : null;

function Avatar({
  avatar,
  image,
  size,
}: {
  avatar: number;
  image: string | null;
  size: number;
}) {
  const art = avatarArt(avatar);
  const Icon = art.icon;
  return (
    <span
      className="pp-avatar"
      aria-hidden="true"
      style={
        {
          "--avatar-from": art.from,
          "--avatar-to": art.to,
          width: size,
          height: size,
        } as CSSProperties
      }
    >
      {image ? (
        <img src={image} alt="" referrerPolicy="no-referrer" />
      ) : (
        <Icon size={Math.round(size * 0.5)} strokeWidth={2.2} />
      )}
    </span>
  );
}

function duration(seconds: number) {
  const minutes = Math.floor(seconds / 60);
  return minutes >= 60
    ? t("{hours} h {minutes} min", {
        hours: String(Math.floor(minutes / 60)),
        minutes: String(minutes % 60),
      })
    : t("{minutes} min", { minutes: String(minutes) });
}
const date = (value: number) =>
  new Date(value).toLocaleDateString(locale, {
    day: "numeric",
    month: "long",
    year: "numeric",
  });

function setMeta(title: string, description: string) {
  document.title = title;
  for (const [selector, value] of [
    ['meta[name="description"]', description],
    ['meta[property="og:title"]', title],
    ['meta[property="og:description"]', description],
  ])
    document.querySelector(selector)?.setAttribute("content", value);
}

export function ProfilePage() {
  const username = usernameFromPath(location.pathname);
  const [state, setState] = useState<State>(
    username ? { kind: "loading" } : { kind: "missing" },
  );
  const [copied, setCopied] = useState(false);
  useEffect(() => {
    document.documentElement.lang = language;
    if (!username) {
      setMeta(t("Page not found · OpenRetro"), t("This page does not exist."));
      return;
    }
    const controller = new AbortController();
    fetch(`${API}/api/profile/${encodeURIComponent(username)}`, {
      signal: controller.signal,
      credentials: "omit",
    })
      .then(async (response) => {
        if (response.status === 404) return setState({ kind: "missing" });
        if (!response.ok) throw new Error(String(response.status));
        const profile = (await response.json()) as PublicProfile;
        setState({ kind: "ready", profile });
      })
      .catch((error) => {
        if (!controller.signal.aborted) setState({ kind: "error" });
        void error;
      });
    return () => controller.abort();
  }, [username]);

  const profile = state.kind === "ready" ? state.profile : null;
  useEffect(() => {
    if (profile)
      setMeta(
        t("{name} on OpenRetro", { name: profile.displayName }),
        profile.bio ||
          t("See {name}'s profile and add them as a friend on OpenRetro.", {
            name: profile.displayName,
          }),
      );
    else if (state.kind === "missing")
      setMeta(
        t("Profile not found · OpenRetro"),
        t("This profile does not exist or is private."),
      );
  }, [profile, state.kind]);

  const look = safeLook(profile);
  const bannerSrc = media(profile?.bannerImage);
  const backgroundSrc = media(profile?.backgroundImage);
  const featured = profile?.recentGames.reduce<RecentGame | null>(
    (best, game) =>
      !best || game.playSeconds > best.playSeconds ? game : best,
    null,
  );
  const totalSeconds =
    profile?.recentGames.reduce((sum, game) => sum + game.playSeconds, 0) ?? 0;

  return (
    <div
      className={`pp pf-theme-${look.theme}${backgroundSrc ? " pp-has-background" : ""}`}
    >
      {backgroundSrc && (
        <span className="pp-background" aria-hidden="true">
          <img src={backgroundSrc} alt="" />
        </span>
      )}
      <header className="pp-nav">
        <a className="brand" href="/" aria-label={t("OpenRetro home")}>
          <img src="/openretro.svg" alt="" width="26" height="26" />
          {"OpenRetro"}
        </a>
        <div className="pp-nav-end">
          <LanguagePicker />
          <a className="pp-button" href="/">
            <Download size={16} />
            {t("Get OpenRetro")}
          </a>
        </div>
      </header>

      <main className="pp-main">
        {state.kind === "loading" && (
          <p className="pp-status" role="status">
            {t("Loading profile…")}
          </p>
        )}
        {state.kind === "error" && (
          <section className="pp-panel pp-empty" role="alert">
            <h1>{t("We couldn't load this profile")}</h1>
            <p>{t("Check your connection and try again.")}</p>
            <button className="pp-button" onClick={() => location.reload()}>
              {t("Try again")}
            </button>
          </section>
        )}
        {state.kind === "missing" && (
          <section className="pp-panel pp-empty">
            <Gamepad2 size={40} aria-hidden="true" />
            <h1>{username ? t("Profile not found") : t("Page not found")}</h1>
            <p>
              {username
                ? t("This profile does not exist or is private.")
                : t("This page does not exist.")}
            </p>
            <a className="pp-button" href="/">
              {t("Go to the OpenRetro home page")}
            </a>
          </section>
        )}
        {profile && (
          <>
            <section className="pp-head" aria-label={profile.displayName}>
              <div className="pp-strip">
                {(bannerSrc || look.banner !== "cover" || !backgroundSrc) && (
                  <span
                    className={`pf-banner${bannerSrc || look.banner === "cover" ? "" : ` pf-banner-${look.banner}`}`}
                    aria-hidden="true"
                  >
                    {bannerSrc && (
                      <img className="pf-banner-image" src={bannerSrc} alt="" />
                    )}
                    {!bannerSrc &&
                      look.banner === "cover" &&
                      featured?.cover && (
                        <img
                          className="pf-banner-art"
                          src={featured.cover}
                          alt=""
                          referrerPolicy="no-referrer"
                          onError={(e) => {
                            e.currentTarget.style.display = "none";
                          }}
                        />
                      )}
                  </span>
                )}
              </div>
              <div className="pp-identity">
                <Avatar
                  avatar={profile.avatar}
                  image={media(profile.avatarImage)}
                  size={152}
                />
                <div className="pp-name">
                  <h1>{profile.displayName}</h1>
                  <p className="pp-handle">@{profile.username}</p>
                  {profile.bio && <p className="pp-bio">{profile.bio}</p>}
                  <p className="pp-member">
                    {t("On OpenRetro since {date}", {
                      date: date(profile.createdAt),
                    })}
                  </p>
                </div>
              </div>
            </section>

            <div className="pp-grid">
              <div className="pp-column">
                {profile.historyVisible && featured && (
                  <section className="pp-panel pp-showcase">
                    <h2 className="pp-panel-title">
                      {t("Most played lately")}
                    </h2>
                    <div className="pp-showcase-body">
                      {featured.cover && (
                        <img
                          className="pp-showcase-glow"
                          src={featured.cover}
                          alt=""
                          aria-hidden="true"
                          referrerPolicy="no-referrer"
                        />
                      )}
                      <div className="pp-cover is-large">
                        <Gamepad2 size={40} aria-hidden="true" />
                        {featured.cover && (
                          <img
                            src={featured.cover}
                            alt=""
                            referrerPolicy="no-referrer"
                            onError={(e) => {
                              e.currentTarget.style.display = "none";
                            }}
                          />
                        )}
                      </div>
                      <div className="pp-showcase-text">
                        <h3>{featured.title}</h3>
                        <p>{featured.console}</p>
                        <dl>
                          {featured.playSeconds >= 60 && (
                            <div>
                              <dt>{t("Time played")}</dt>
                              <dd>{duration(featured.playSeconds)}</dd>
                            </div>
                          )}
                          <div>
                            <dt>{t("Last played")}</dt>
                            <dd>{date(featured.lastPlayedAt)}</dd>
                          </div>
                        </dl>
                      </div>
                    </div>
                  </section>
                )}

                <section className="pp-panel">
                  <div className="pp-panel-title">
                    <h2>{t("Recently played")}</h2>
                    {!profile.historyVisible ? (
                      <LockKeyhole size={15} aria-label={t("Private")} />
                    ) : totalSeconds >= 60 ? (
                      <span>
                        {t("{time} played recently", {
                          time: duration(totalSeconds),
                        })}
                      </span>
                    ) : null}
                  </div>
                  {!profile.historyVisible ? (
                    <div className="pp-empty-inline">
                      <p>
                        {t("This player keeps their recent games private.")}
                      </p>
                    </div>
                  ) : profile.recentGames.length ? (
                    <ol className="pp-game-list">
                      {profile.recentGames.map((game) => (
                        <li key={`${game.title}\n${game.console}`}>
                          <div className="pp-cover">
                            <Gamepad2 size={22} aria-hidden="true" />
                            {game.cover && (
                              <img
                                src={game.cover}
                                alt=""
                                loading="lazy"
                                referrerPolicy="no-referrer"
                                onError={(e) => {
                                  e.currentTarget.style.display = "none";
                                }}
                              />
                            )}
                          </div>
                          <div className="pp-game-name">
                            <h3>{game.title}</h3>
                            <p>{game.console}</p>
                          </div>
                          <div className="pp-game-time">
                            {game.playSeconds >= 60 && (
                              <strong>{duration(game.playSeconds)}</strong>
                            )}
                            <span>{date(game.lastPlayedAt)}</span>
                          </div>
                        </li>
                      ))}
                    </ol>
                  ) : (
                    <div className="pp-empty-inline">
                      <p>{t("No recent games yet.")}</p>
                    </div>
                  )}
                </section>
              </div>

              <aside className="pp-panel pp-add">
                <h2 className="pp-panel-title">
                  {t("Play with {name}", { name: profile.displayName })}
                </h2>
                <div className="pp-add-body">
                  <p>
                    {t("In OpenRetro, open Friends and add this friend code:")}
                  </p>
                  <button
                    className="pp-code"
                    onClick={() =>
                      void navigator.clipboard
                        .writeText(profile.friendCode)
                        .then(() => {
                          setCopied(true);
                          setTimeout(() => setCopied(false), 2000);
                        })
                    }
                    aria-label={t("Copy friend code")}
                  >
                    <span>{profile.friendCode}</span>
                    {copied ? <Check size={16} /> : <Copy size={16} />}
                  </button>
                  <span className="pp-copied" role="status">
                    {copied ? t("Copied") : ""}
                  </span>
                  <a className="pp-button is-wide" href="/">
                    <Download size={16} />
                    {t("Get OpenRetro for free")}
                  </a>
                </div>
              </aside>
            </div>
          </>
        )}
      </main>
    </div>
  );
}
