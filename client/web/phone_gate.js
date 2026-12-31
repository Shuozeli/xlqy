// The page a phone shows before the web client loads: get the Android app.
//
// The web client is drawn for a computer: on a phone its text is a third of
// the size and its keys are smaller than a fingertip. So a phone is told where
// the app is, before anything large is downloaded, and may still go on; the
// choice is remembered. An iPhone hears that there is no app for it and where
// the computer version is, never of the Android package. Computers, tablets,
// touch laptops and the Electron shell never see it. web/loading.js asks
// (`ask`) and waits for the answer.
(function (root) {
  "use strict";

  const ANDROID_PAGE = "https://xlqy.koevol.com/download/#android";
  const COMPUTER_PAGE = "https://xlqy.koevol.com/download/";
  const CHOICE = "xlqy.phone-web";
  // The narrow side of the largest phones is below 500 CSS pixels, of the
  // smallest tablets about 600.
  const PHONE_SIDE = 600;

  const TEXT = {
    zh: {
      android: {
        title: "手机请下载安装版",
        lines: [
          "网页版是给电脑做的，在手机上字和按键都很小。",
          "安卓安装包约 1.3 GB，在 QQ 群文件里。怎么进群、怎么安装，下载页上有。",
        ],
        go: "去下载页",
      },
      apple: {
        title: "苹果手机还没有安装版",
        lines: [
          "请用电脑玩：Windows 电脑和苹果电脑都有安装版。",
          "也可以在这里用网页版，不过它是给电脑做的，在手机上字和按键都很小。",
        ],
        go: "看电脑版下载页",
      },
      stay: "仍要用网页版",
    },
    en: {
      android: {
        title: "Get the Android app",
        lines: [
          "The web version is made for computers: on a phone its text and keys are very small.",
          "The app is about 1.3 GB and is shared in the QQ group. The download page explains how to get it.",
        ],
        go: "Open the download page",
      },
      apple: {
        title: "There is no iPhone app yet",
        lines: [
          "Please play on a computer: there are versions for Windows and for the Mac.",
          "You can also use the web version here, but it is made for computers: on a phone its text and keys are very small.",
        ],
        go: "Get the computer version",
      },
      stay: "Use the web version anyway",
    },
  };

  /** A small screen worked by a finger. A touch laptop's first pointer is fine. */
  function isPhone(window) {
    const screen = window.screen || {};
    const side = Math.min(screen.width || Infinity, screen.height || Infinity);
    const coarse = !!(window.matchMedia && window.matchMedia("(pointer: coarse)").matches);
    return coarse && side < PHONE_SIDE;
  }

  function isApple(window) {
    return /iPhone|iPod/.test((window.navigator && window.navigator.userAgent) || "");
  }

  function chosen(window) {
    try {
      return window.localStorage.getItem(CHOICE) === "1";
    } catch (_error) {
      return false; // blocked storage: asked again next time
    }
  }

  function remember(window) {
    try {
      window.localStorage.setItem(CHOICE, "1");
    } catch (_error) {
      // asked again next time
    }
  }

  function needed(window) {
    const desktop = new URLSearchParams(window.location.search || "").get("desktop-shell") === "electron";
    return !desktop && isPhone(window) && !chosen(window);
  }

  /** Shows the page when it is needed: a promise of 「仍要用网页版」, or null. */
  function ask(window, locale) {
    if (!needed(window)) return null;
    const page = window.document.getElementById("xlqy-phone");
    if (!page) return null;
    const text = TEXT[locale] || TEXT.zh;
    const apple = isApple(window);
    const words = apple ? text.apple : text.android;
    page.querySelector(".xlqy-phone-title").textContent = words.title;
    page.querySelectorAll(".xlqy-phone-line").forEach((line, at) => {
      line.textContent = words.lines[at] || "";
    });
    const go = page.querySelector(".xlqy-phone-go");
    go.textContent = words.go;
    go.href = apple ? COMPUTER_PAGE : ANDROID_PAGE;
    const stay = page.querySelector(".xlqy-phone-stay");
    stay.textContent = text.stay;
    page.hidden = false;
    return new Promise((resolve) => {
      stay.addEventListener("click", () => {
        remember(window);
        page.remove();
        resolve();
      });
    });
  }

  const api = { ANDROID_PAGE, COMPUTER_PAGE, CHOICE, TEXT, isPhone, needed, ask };
  if (typeof module !== "undefined" && module.exports) {
    module.exports = api;
  } else {
    root.xlqyPhoneGate = api;
  }
})(typeof window !== "undefined" ? window : globalThis);
