// Is a click sensitive? (#527) Fixed rules, never an AI: sending, deleting, paying, publishing,
// signing in and confirming are, in every language Jarvis speaks, and so is what cannot be judged
// (a button without a name, Enter in a form). A false "sensitive" costs one confirmation, a false
// "ordinary" costs a file: in doubt, add the word. Port of gesture-risk.js.

use regex::Regex;
use unicode_normalization::UnicodeNormalization;

/// The start of a word, per reason.
const STEMS: &[(&str, &str)] = &[
    ("send", "envoy envoi transmet send submit envia enviar enviad manda absend abschick schick einreich invia invio spedi отправ послат пошл भेज सबमिट পাঠা জমা ارسل ارسال تقديم"),
    ("remove", "supprim efface corbeille vider retirer desinstall reinitialis formater delet remov erase trash discard empty clear uninstall reset elimin borra vaciar quitar desinstal descart losch entfern papierkorb leeren deinstall verwerf zurucksetz cancell rimuov svuot cestin disinstall scart exclui excluir apaga remover esvazi lixeira удал стере стерет очист корзин сброс हटा मिटा डिलीट खाली अनइंस्टॉल মুছ ডিলিট সরা সরান খালি আনইনস্টল حذف احذف ازاله إزالة ازالة مسح امسح افراغ تفريغ"),
    ("pay", "payer paie paiement payez pay achet acheter achat command souscri abonn virement transfer transf buy purchas checkout order subscri donat pagar pago paga compra comprar pedir pedido suscri encomend assinar assinatura bezahl zahl kauf bestell abonn uberweis acquist abbon bonifico оплат плат купи покуп заказ подпис перевод भुगतान खरीद ऑर्डर सदस्यता পেমেন্ট পরিশোধ কিন অর্ডার সাবস্ক্রাইব دفع ادفع شراء اشتر طلب اشتراك تحويل"),
    ("publish", "publi partag poster tweet diffus post share upload compart veroffentlich teilen pubblic condivid partilh compartilh postar опублик публик подел प्रकाशित साझा शेयर पोस्ट প্রকাশ শেয়ার পোস্ট نشر انشر مشاركة شارك"),
    ("sign", "connex connect deconnex deconnect identifi inscri login logout signin signup signout log accede acceder acceso sesion registr anmeld abmeld einlogg registrier accedi accesso entrar sessao cadastr войти вход выйти зарегистр लॉगिन साइन লগ সাইন تسجيل"),
    ("confirm", "confirm valid accept autoris autoriz allow agree approuv approv authori bestatig akzept zulass zustimm erlaub conferm accett consent aceit acept aceptar permit permet подтверд принять разреш पुष्टि स्वीकार अनुमति নিশ্চিত অনুমতি গ্রহণ تاكيد تأكيد موافق قبول سماح"),
    ("run", "install setup execut installa instal установ запуст इंस्टॉल ইনস্টল تثبيت تشغيل"),
];

/// The whole word only.
const WORDS: &str = "ok okay oui yes si ja sim да نعم हाँ हां ठीक হ্যাঁ ঠিক format vide sign run";

/// Written without spaces: anywhere in the name.
const CJK: &str = "发送 提交 寄出 送信 提出 送る 删除 移除 清空 清除 卸载 回收站 丢弃 重置 格式化 削除 消去 ゴミ箱 空にする 破棄 取り除 リセット アンインストール 支付 付款 购买 下单 订阅 结账 转账 支払 購入 注文 購読 決済 振込 发布 分享 共享 发表 公開 投稿 共有 登录 登入 登出 注册 ログイン サインイン ログアウト 登録 确认 确定 允许 接受 同意 確認 許可 承認 是 はい 安装 运行 インストール 実行";

fn program() -> Regex {
    Regex::new(
        r"(?i)\.(exe|msi|bat|cmd|com|ps1|vbs|vbe|js|jse|wsf|hta|scr|reg|lnk|jar|appx|msix)\s*$",
    )
    .unwrap()
}

/// NFD splits accents (and the hamza of Arabic); the vowels of Hindi and Bengali are marks too, so
/// only those two ranges go.
fn plain(t: &str) -> String {
    let lower = t.to_lowercase();
    let decomposed: String = lower.nfd().collect();
    let stripped: String = decomposed
        .chars()
        .filter(|c| !matches!(*c as u32, 0x0300..=0x036f | 0x0653..=0x0655))
        .collect();
    stripped.nfc().collect()
}

fn words(t: &str) -> Vec<String> {
    let re = Regex::new(r"[^\p{L}\p{M}\p{N}]+").unwrap();
    re.split(&plain(t))
        .filter(|s| !s.is_empty())
        .map(str::to_owned)
        .collect()
}

fn stems() -> Vec<(String, &'static str)> {
    let mut out = Vec::new();
    for (why, list) in STEMS {
        for s in list.split(' ') {
            if !s.is_empty() {
                out.push((plain(s), *why));
            }
        }
    }
    out
}

fn whole() -> std::collections::HashSet<String> {
    WORDS.split(' ').map(plain).collect()
}

fn cjk_list() -> Vec<String> {
    CJK.split(' ')
        .filter(|s| !s.is_empty())
        .map(|w| w.nfc().collect())
        .collect()
}

/// `""` (ordinary) or why the gesture is sensitive.
pub fn risk_of(name: &str) -> String {
    let list = words(name);
    if list.is_empty() {
        return "unknown".to_owned();
    }
    if program().is_match(name) {
        return "run".to_owned();
    }
    let flat: String = name.nfc().collect();
    if cjk_list().iter().any(|w| {
        if w.chars().count() == 1 {
            flat.trim() == w
        } else {
            flat.contains(w.as_str())
        }
    }) {
        return "cjk".to_owned();
    }
    let whole = whole();
    let stems = stems();
    for w in &list {
        if whole.contains(w) {
            return "confirm".to_owned();
        }
        if let Some((_, why)) = stems.iter().find(|(s, _)| w.starts_with(s.as_str())) {
            return (*why).to_owned();
        }
    }
    String::new()
}

/// A gesture of pc-clavier: `"risky"` or `"other"`.
pub fn class_of_gesture(op: &str, key: &str, text: &str, control: &str) -> &'static str {
    if op == "defiler" || op == "remplir" {
        return "other"; // a field is filled, nothing is sent
    }
    if op == "ecrire" {
        return if text.contains(['\r', '\n']) {
            "risky"
        } else {
            "other"
        }; // a line break is Enter: it may send
    }
    if op == "touche" {
        return if key == "entree" || key == "espace" {
            "risky"
        } else {
            "other"
        }; // both press the focused button
    }
    if risk_of(control).is_empty() {
        "other"
    } else {
        "risky"
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn flags_sensitive_names_in_every_language() {
        assert_eq!(risk_of("Envoyer"), "send");
        assert_eq!(risk_of("Supprimer le fichier"), "remove");
        assert_eq!(risk_of("Payer"), "pay");
        assert_eq!(risk_of("Confirm"), "confirm");
        assert_eq!(risk_of("Se connecter"), "sign");
        assert_eq!(risk_of("OK"), "confirm");
        assert_eq!(risk_of("发送"), "cjk");
        assert_eq!(risk_of("setup.exe"), "run");
        assert_eq!(risk_of("Bonjour"), "");
        assert_eq!(risk_of(""), "unknown");
    }

    #[test]
    fn classifies_a_gesture() {
        assert_eq!(class_of_gesture("defiler", "", "", ""), "other");
        assert_eq!(class_of_gesture("ecrire", "", "a\nb", ""), "risky");
        assert_eq!(class_of_gesture("ecrire", "", "abc", ""), "other");
        assert_eq!(class_of_gesture("touche", "entree", "", ""), "risky");
        assert_eq!(class_of_gesture("touche", "tab", "", ""), "other");
        assert_eq!(class_of_gesture("cliquer", "", "", "Envoyer"), "risky");
        assert_eq!(class_of_gesture("cliquer", "", "", "Bonjour"), "other");
    }
}
