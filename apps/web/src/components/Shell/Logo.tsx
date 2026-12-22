import logo from "@web/assets/images/logo.png";

export function Logo() {
  return (
    <span className="flex items-center gap-2 text-ink">
      <img src={logo} alt="" className="logo-mark" width={30} height={30} />
      <span className="font-serif text-[19px] font-bold">
        Networth<span className="text-accent">DB</span>
      </span>
    </span>
  );
}
