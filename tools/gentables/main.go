// 把 Go 标准库里的 Unicode 属性表导出成区间表，供 rebec 精确复现 Lute 的判断。
//
// 为什么不在 Rust 侧重算：Lute 用的是 Go 的 unicode 包和 x/text/width，
// 版本和范围都是固定的。自己按语义推一遍必然有偏差。
//
// 输出 JSON：{ "cjk": [[lo,hi],...], "print": [...], "punct": [...], "fullWidth": [...] }
package main

import (
	"encoding/json"
	"fmt"
	"os"
	"unicode"

	"golang.org/x/text/width"
)

type span struct {
	Lo uint32 `json:"lo"`
	Hi uint32 `json:"hi"`
}

// scan 遍历整个码位空间，把 pred 为真的连续区间收集起来（跳过代理区）。
func scan(pred func(rune) bool) []span {
	var out []span
	var start rune = -1
	for cp := rune(0); cp <= unicode.MaxRune; cp++ {
		if cp >= 0xD800 && cp <= 0xDFFF {
			if start >= 0 {
				out = append(out, span{Lo: uint32(start), Hi: uint32(cp - 1)})
				start = -1
			}
			continue
		}
		if pred(cp) {
			if start < 0 {
				start = cp
			}
			continue
		}
		if start >= 0 {
			out = append(out, span{Lo: uint32(start), Hi: uint32(cp - 1)})
			start = -1
		}
	}
	if start >= 0 {
		out = append(out, span{Lo: uint32(start), Hi: uint32(unicode.MaxRune)})
	}
	return out
}

func isCJK(r rune) bool {
	return unicode.Is(unicode.Han, r) || unicode.Is(unicode.Lm, r) ||
		unicode.Is(unicode.Hiragana, r) || unicode.Is(unicode.Katakana, r) ||
		unicode.Is(unicode.Hangul, r)
}

func isFullWidth(r rune) bool {
	kind := width.LookupRune(r).Kind()
	return kind == width.EastAsianWide || kind == width.EastAsianFullwidth
}

func main() {
	result := map[string][]span{
		"cjk":       scan(isCJK),
		"print":     scan(unicode.IsPrint),
		"punct":     scan(unicode.IsPunct),
		"fullWidth": scan(isFullWidth),
		"space":     scan(unicode.IsSpace),
	}
	data, err := json.Marshal(result)
	if err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	out := "D:/dev/rebec/src/lute/unicode_tables.json"
	if err := os.WriteFile(out, data, 0o644); err != nil {
		fmt.Fprintln(os.Stderr, err)
		os.Exit(1)
	}
	fmt.Printf("cjk=%d print=%d punct=%d fullWidth=%d 字节=%d\n",
		len(result["cjk"]), len(result["print"]), len(result["punct"]), len(result["fullWidth"]), len(data))
}
