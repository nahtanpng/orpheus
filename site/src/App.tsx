import { useEffect } from "react";
import { BoardDemo } from "./components/BoardDemo";
import { Faq } from "./components/Faq";
import { Features } from "./components/Features";
import { Footer } from "./components/Footer";
import { Header } from "./components/Header";
import { Hero } from "./components/Hero";
import { Install } from "./components/Install";
import { Review } from "./components/Review";
import { Steps } from "./components/Steps";
import { Teams } from "./components/Teams";
import { type Lang, useLang } from "./i18n";
import { useDownload } from "./useDownload";

export function App({ initial }: { initial?: Lang }) {
  const { lang, setLang, t } = useLang(initial);
  const download = useDownload();
  // The browser looks for the anchor of the address before the page is drawn.
  useEffect(() => {
    // In braces: in Chrome this returns a promise, which React would call as a cleanup.
    void document.getElementById(location.hash.slice(1))?.scrollIntoView({ behavior: "instant" });
  }, []);
  return (
    <>
      <Header t={t} lang={lang} setLang={setLang} download={download} />
      <main>
        <Hero t={t} download={download} />
        <BoardDemo t={t} />
        <Steps t={t} />
        <Review t={t} />
        <Teams t={t} />
        <Features t={t} />
        <Install t={t} lang={lang} download={download} />
        <Faq t={t} />
      </main>
      <Footer t={t} download={download} />
    </>
  );
}
