import logo from "@web/assets/images/logo.svg";
import wordmark from "@web/assets/images/wordmark.svg";
import wordmarkWhite from "@web/assets/images/wordmark-white.svg";

export function Logo() {
  return (
    <span className="flex items-center gap-1.5">
      <img src={logo} alt="" width={30} height={30} />
      <img
        src={wordmark}
        alt="NetworthDB"
        width={110}
        height={23}
        className="in-data-[theme=dark]:hidden"
      />
      <img
        src={wordmarkWhite}
        alt="NetworthDB"
        width={110}
        height={23}
        className="hidden in-data-[theme=dark]:block"
      />
    </span>
  );
}
