#!/usr/bin/env bash
# 一次性在本机建一个自签代码签名身份，让打包产物跨重编译保持同一个身份。
#
# 为什么需要它（2026-11-26 实测，CHG-020 事实 6）：adhoc 签名没有可锚的证书，
# 系统只能按 cdhash 记这条授权，每重打包一次哈希就变、用户已勾的屏幕录制当场作废。
# 换成自签证书后 designated requirement 锚在证书上，重编译不再影响那一行。
#
# 密钥不进仓库：每次运行现生成，只落进登录钥匙串，临时文件退出即删。
# 撤销：security delete-identity -c "IceTranslator Local Code Signing" ~/Library/Keychains/login.keychain-db
set -euo pipefail

CERT_NAME="IceTranslator Local Code Signing"
DAYS=3650
KEYCHAIN="$HOME/Library/Keychains/login.keychain-db"

if security find-identity -v -p codesigning | grep -q "$CERT_NAME"; then
  echo "身份已存在，不重复建：$CERT_NAME"
  exit 0
fi

OPENSSL="$(command -v openssl || echo /opt/homebrew/opt/openssl/bin/openssl)"
[ -x "$OPENSSL" ] || { echo "没找到 openssl，先装一个（brew install openssl）"; exit 1; }
[ -f "$KEYCHAIN" ] || { echo "没找到登录钥匙串：$KEYCHAIN"; exit 1; }

TMP="$(mktemp -d)"
trap 'rm -rf "$TMP"' EXIT

# 半截状态自愈：只有证书没有私钥时，codesign 用不了它，find-identity 也列不出——
# 留着只会让人以为建好了。删掉重做。
security delete-certificate -c "$CERT_NAME" "$KEYCHAIN" 2>/dev/null || true

# CA:TRUE + codeSigning：自签的这张既是根也是叶子，签名直接用它。
# 私钥要和证书一起进 pkcs12：security import 单独导 PEM 私钥造出一个没主的孤儿密钥，删都不好删。
"$OPENSSL" req -x509 -newkey rsa:2048 -nodes -keyout "$TMP/key.pem" -out "$TMP/cert.pem" \
  -days "$DAYS" -subj "/CN=$CERT_NAME" \
  -addext "basicConstraints=critical,CA:TRUE" \
  -addext "keyUsage=critical,digitalSignature,keyCertSign" \
  -addext "extendedKeyUsage=codeSigning" 2>"$TMP/openssl.log" \
  || { echo "生成证书失败："; cat "$TMP/openssl.log"; exit 1; }

# 口令是这次现编的随机值，只活过这一条命令（p12 文件退出即删），不进任何文件、不打印。
PASS="$("$OPENSSL" rand -hex 16)"
export PASS
"$OPENSSL" pkcs12 -export -inkey "$TMP/key.pem" -in "$TMP/cert.pem" \
  -out "$TMP/identity.p12" -passout env:PASS 2>>"$TMP/openssl.log" \
  || { echo "打包身份失败："; cat "$TMP/openssl.log"; exit 1; }

# -T 只放行 codesign，-A 那种"任何应用都能拿密钥"不要。
# -P 会把口令短暂暴露在进程参数里（security 没有环境变量入口）——换的是本地开发身份，值一致就行。
security import "$TMP/identity.p12" -k "$KEYCHAIN" -f pkcs12 -P "$PASS" -T /usr/bin/codesign
unset PASS
security add-trusted-cert -p codeSign -k "$KEYCHAIN" "$TMP/cert.pem"

security find-identity -v -p codesigning | grep -q "$CERT_NAME" \
  || { echo "导入后系统仍不认这张身份，看上面 find-identity 的输出"; exit 1; }

echo "建好了：$CERT_NAME（$DAYS 天，只在登录钥匙串）"
echo "第一次用它签名时系统可能弹一次钥匙串授权，点「始终允许」。"
echo "不弹框却报用不了钥匙，就自己敲这一行放行 codesign（要登录钥匙串密码，我不代敲）："
echo "  read -s -p '登录钥匙串密码: ' KP && security set-key-partition-list -S apple-tool:,apple:,codesign: -s -k \"\$KP\" \"$KEYCHAIN\" && unset KP"
