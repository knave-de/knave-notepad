//! Pinned grammars. Each is the official WebAssembly build from its project's release,
//! with the color queries from the same version. To update one, change its version and
//! BLAKE3 checksums together, then run the ignored test in the parent module.
use super::{Asset, Grammar};

pub(super) const GRAMMARS: &[Grammar] = &[
    Grammar {
        name: "rust",
        title: "Rust",
        aliases: &["rs"],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-rust/releases/download/v0.24.2/tree-sitter-rust.wasm",
            hash: "cb655519a2ec33ad237b25a5e56460bd18112a7d26bfeeb36d1cb7d5cb64f53c",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-rust/77a3747266f4d621d0757825e6b11edcbf991ca5/queries/highlights.scm",
            hash: "5400417adf2f5703c6b97d8680fe7761fde6544f37f6a4a58dfbe91006e471a8",
        }],
        // The official pattern for constants has a stray quote and never matches.
        extra: r#"((identifier) @constant (#match? @constant "^[A-Z][A-Z\\d_]+$"))"#,
    },
    Grammar {
        name: "python",
        title: "Python",
        aliases: &["py", "python3"],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-python/releases/download/v0.25.0/tree-sitter-python.wasm",
            hash: "0bade44054aa795718a0e578a4e1ee7a178ae2701b03f2fffff6dcc036569bbb",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-python/293fdc02038ee2bf0e2e206711b69c90ac0d413f/queries/highlights.scm",
            hash: "9002bd245aed609b990067d08b9bac5f6b8268895c9bd4da4da66a1332f699d2",
        }],
        extra: "",
    },
    Grammar {
        name: "javascript",
        title: "JavaScript",
        aliases: &["js", "jsx", "mjs", "node"],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-javascript/releases/download/v0.25.0/tree-sitter-javascript.wasm",
            hash: "f032a9022d2ea8f12084da5bc87c481149a72d496c2377288c18c8ee24c24425",
        },
        queries: &[
            Asset {
                url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-javascript/44c892e0be055ac465d5eeddae6d3e194424e7de/queries/highlights.scm",
                hash: "3e5efd5b8d5dc94b49d876cbc2f38d26cabd7e6133dafc0cfb409b25a1e1c61c",
            },
            Asset {
                url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-javascript/44c892e0be055ac465d5eeddae6d3e194424e7de/queries/highlights-jsx.scm",
                hash: "a4df6a3920eaf742992d43c476ae3f303cb349d42b009e5e324b34e0227d135f",
            },
        ],
        extra: "",
    },
    Grammar {
        name: "typescript",
        title: "TypeScript",
        aliases: &["ts"],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-typescript/releases/download/v0.23.2/tree-sitter-typescript.wasm",
            hash: "54531d7f858516451e7442686af449b1f30a460fd3cb3506e00d6956960395eb",
        },
        queries: &[
            Asset {
                url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-javascript/44c892e0be055ac465d5eeddae6d3e194424e7de/queries/highlights.scm",
                hash: "3e5efd5b8d5dc94b49d876cbc2f38d26cabd7e6133dafc0cfb409b25a1e1c61c",
            },
            Asset {
                url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-typescript/f975a621f4e7f532fe322e13c4f79495e0a7b2e7/queries/highlights.scm",
                hash: "4bda210457336c44dfcac6330061742abfa18b2861e6c175238f7d9ec8d22716",
            },
        ],
        extra: "",
    },
    Grammar {
        name: "tsx",
        title: "TSX",
        aliases: &[],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-typescript/releases/download/v0.23.2/tree-sitter-tsx.wasm",
            hash: "e962e1f42274da22b750c193072bdad99fc9cc4b98cd1dfc62984f4b549c3712",
        },
        queries: &[
            Asset {
                url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-javascript/44c892e0be055ac465d5eeddae6d3e194424e7de/queries/highlights.scm",
                hash: "3e5efd5b8d5dc94b49d876cbc2f38d26cabd7e6133dafc0cfb409b25a1e1c61c",
            },
            Asset {
                url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-javascript/44c892e0be055ac465d5eeddae6d3e194424e7de/queries/highlights-jsx.scm",
                hash: "a4df6a3920eaf742992d43c476ae3f303cb349d42b009e5e324b34e0227d135f",
            },
            Asset {
                url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-typescript/f975a621f4e7f532fe322e13c4f79495e0a7b2e7/queries/highlights.scm",
                hash: "4bda210457336c44dfcac6330061742abfa18b2861e6c175238f7d9ec8d22716",
            },
        ],
        extra: "",
    },
    Grammar {
        name: "json",
        title: "JSON",
        aliases: &["jsonc", "json5"],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-json/releases/download/v0.24.8/tree-sitter-json.wasm",
            hash: "10b304fff53bed2bc36b5b73e3000a0af32fdb9b2b7ee6e3d60e073b5d4693d9",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-json/ee35a6ebefcef0c5c416c0d1ccec7370cfca5a24/queries/highlights.scm",
            hash: "73238b8d37b8a4a247f457f71f9c7dcbe43079435b09f9a5e15b4cbd8c40b240",
        }],
        extra: "",
    },
    Grammar {
        name: "bash",
        title: "Shell",
        aliases: &["sh", "shell", "zsh"],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-bash/releases/download/v0.25.1/tree-sitter-bash.wasm",
            hash: "54b6ceb68c62679549050bbd0021edc77d5c0c1805976e5f5208103e259282a0",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-bash/a06c2e4415e9bc0346c6b86d401879ffb44058f7/queries/highlights.scm",
            hash: "90b8dc84934c896a17c650e5489129f686f6cb0f89fa27cd27b0a2904dad4501",
        }],
        extra: "",
    },
    Grammar {
        name: "c",
        title: "C",
        aliases: &["h"],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-c/releases/download/v0.24.2/tree-sitter-c.wasm",
            hash: "6272dd3d8ff4f2910facdb8728e25bdcdb5a65e0448391ab9fa22c4ad741da76",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-c/b780e47fc780ddc8da13afa35a3f4ed5c157823d/queries/highlights.scm",
            hash: "de085970b3f9d68885981908fcb2af4940f5818e85eb0c3e3bd4af8b899b9a0a",
        }],
        extra: "",
    },
    Grammar {
        name: "cpp",
        title: "C++",
        aliases: &["c++", "cc", "cxx", "hpp"],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-cpp/releases/download/v0.23.4/tree-sitter-cpp.wasm",
            hash: "d7d849e208648f095cbe1cb04a353d0ef75328ed70b88f39dc71f2a8d9494f7e",
        },
        queries: &[
            Asset {
                url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-c/b780e47fc780ddc8da13afa35a3f4ed5c157823d/queries/highlights.scm",
                hash: "de085970b3f9d68885981908fcb2af4940f5818e85eb0c3e3bd4af8b899b9a0a",
            },
            Asset {
                url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-cpp/f41e1a044c8a84ea9fa8577fdd2eab92ec96de02/queries/highlights.scm",
                hash: "fa2355a6b6d2d0af54a53660653d75cb4bfa4cc2f0d127634565c1067555010d",
            },
        ],
        extra: "",
    },
    Grammar {
        name: "go",
        title: "Go",
        aliases: &["golang"],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-go/releases/download/v0.25.0/tree-sitter-go.wasm",
            hash: "006b2b9778d3078e066d1ddd1715e71bddf18d190269654ad600ba207047f72f",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-go/1547678a9da59885853f5f5cc8a99cc203fa2e2c/queries/highlights.scm",
            hash: "ae32035364f41e287f9821e79bd37b851152398599c1d4d4ee2065f512ef830b",
        }],
        extra: "",
    },
    Grammar {
        name: "html",
        title: "HTML",
        aliases: &["htm"],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-html/releases/download/v0.23.2/tree-sitter-html.wasm",
            hash: "5aadaa3231911773ccbe0d8887fa6a8eebd015b8da9f4ac3326c6b48e3934f54",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-html/5a5ca8551a179998360b4a4ca2c0f366a35acc03/queries/highlights.scm",
            hash: "bd45596b6e19b17fe13ccac861db393de75bdc7b320cd1c2fde6ad0203608400",
        }],
        extra: "",
    },
    Grammar {
        name: "css",
        title: "CSS",
        aliases: &[],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-css/releases/download/v0.25.0/tree-sitter-css.wasm",
            hash: "68b542245969c668d47e27d6a05059389d81e7b5645270ec3ecb3108e0e34774",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-css/dda5cfc5722c429eaba1c910ca32c2c0c5bb1a3f/queries/highlights.scm",
            hash: "8ff2571c17ea503fe7939469cf705af842987de313a944bcb28b635f5e0bd4f3",
        }],
        extra: "",
    },
    Grammar {
        name: "java",
        title: "Java",
        aliases: &[],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-java/releases/download/v0.23.5/tree-sitter-java.wasm",
            hash: "a9f4714922f7d7599966a18e58040e6f0b288c5d63ed14511260fcae03823adf",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-java/94703d5a6bed02b98e438d7cad1136c01a60ba2c/queries/highlights.scm",
            hash: "95a5846461dd0164003cc1e0c72f985e3261f8c47045f6e888c11385ca36cbfc",
        }],
        extra: "",
    },
    Grammar {
        name: "ruby",
        title: "Ruby",
        aliases: &["rb"],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-ruby/releases/download/v0.23.1/tree-sitter-ruby.wasm",
            hash: "2ed721a6d646a573988c8becc48fba71756fe8f50f6b4342d9a25141f4742426",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-ruby/71bd32fb7607035768799732addba884a37a6210/queries/highlights.scm",
            hash: "f869b38c22375fae18cc14b6d046a911a034fb3a2b6cbe9898ceb6059b2936df",
        }],
        extra: "",
    },
    Grammar {
        name: "php",
        title: "PHP",
        aliases: &[],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-php/releases/download/v0.26.0/tree-sitter-php.wasm",
            hash: "652bbdc16221d24b27c7aad51d7cb8a5e1613c61f04a6d81cb4758f6f55f1315",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-php/5c10d02ee7baab9c3dc3b269707bf8376b332b12/queries/highlights.scm",
            hash: "a54d9cbd8e8f793342a65273fb3d3b722b67ff8e8c75670d9bfd840e4a360d52",
        }],
        extra: "",
    },
    Grammar {
        name: "php_only",
        title: "PHP",
        aliases: &[],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-php/releases/download/v0.26.0/tree-sitter-php_only.wasm",
            hash: "9b0a01b025d5ea1cdd0a15ad2e141692ee85cd2ba43498e61b76b61e51ce8c14",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-php/5c10d02ee7baab9c3dc3b269707bf8376b332b12/queries/highlights.scm",
            hash: "a54d9cbd8e8f793342a65273fb3d3b722b67ff8e8c75670d9bfd840e4a360d52",
        }],
        extra: "",
    },
    Grammar {
        name: "c_sharp",
        title: "C#",
        aliases: &["cs", "csharp", "c#"],
        wasm: Asset {
            url: "https://github.com/tree-sitter/tree-sitter-c-sharp/releases/download/v0.25.1/tree-sitter-c_sharp.wasm",
            hash: "2e45d48abfbb7fc18568660bc2b0a617c91ca417bb3d313292b462db35870983",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter/tree-sitter-c-sharp/5d0a9d993d8b6d0c531979d3d27158c17a033679/queries/highlights.scm",
            hash: "dd54c2dabf525b6518e6cc8f7d453b50cf7a73f1baeed370032658ed27c3026d",
        }],
        extra: "",
    },
    Grammar {
        name: "toml",
        title: "TOML",
        aliases: &[],
        wasm: Asset {
            url: "https://github.com/tree-sitter-grammars/tree-sitter-toml/releases/download/v0.7.0/tree-sitter-toml.wasm",
            hash: "96842c6fdcd41e5abeece4edde7b42b2f6675b727aaebafd66696ac674f903d3",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter-grammars/tree-sitter-toml/64b56832c2cffe41758f28e05c756a3a98d16f41/queries/highlights.scm",
            hash: "3c0a1a04a547c5b12b3b8055f238afaf4f67d6997d4bfee20c8acc2c4faf96b9",
        }],
        extra: "",
    },
    Grammar {
        name: "yaml",
        title: "YAML",
        aliases: &["yml"],
        wasm: Asset {
            url: "https://github.com/tree-sitter-grammars/tree-sitter-yaml/releases/download/v0.7.2/tree-sitter-yaml.wasm",
            hash: "9a7bfc8b86650cfafaf25a5ce641b5b3245bc54ae84c328902bd37a034d1c73b",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter-grammars/tree-sitter-yaml/7708026449bed86239b1cd5bce6e3c34dbca6415/queries/highlights.scm",
            hash: "4e9ea639f98f09e86c49e3fe1b7066b584ab6a208911a30268a1b926be7f2fe8",
        }],
        extra: "",
    },
    Grammar {
        name: "lua",
        title: "Lua",
        aliases: &[],
        wasm: Asset {
            url: "https://github.com/tree-sitter-grammars/tree-sitter-lua/releases/download/v0.5.0/tree-sitter-lua.wasm",
            hash: "5fe269cc56b8598a46dcde57d2314e6b3348e1c47140dd6df547d12362f29ed6",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter-grammars/tree-sitter-lua/10fe0054734eec83049514ea2e718b2a56acd0c9/queries/highlights.scm",
            hash: "8ef7b56df9d8a8bf152ae9fac6931e48189d826305b98f52a6d9a59eaf02cc2d",
        }],
        extra: "",
    },
    Grammar {
        name: "zig",
        title: "Zig",
        aliases: &[],
        wasm: Asset {
            url: "https://github.com/tree-sitter-grammars/tree-sitter-zig/releases/download/v1.1.2/tree-sitter-zig.wasm",
            hash: "6700b82efaeffe1b6e769b7875f87c4457862e8e0bd8e14d2e5fa9d31d09e57b",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter-grammars/tree-sitter-zig/b670c8df85a1568f498aa5c8cae42f51a90473c0/queries/highlights.scm",
            hash: "1f2712e6857a85f003aeb70d44816e86980340e056e126b6579b6a9011ec7979",
        }],
        extra: "",
    },
    Grammar {
        name: "xml",
        title: "XML",
        aliases: &["svg"],
        wasm: Asset {
            url: "https://github.com/tree-sitter-grammars/tree-sitter-xml/releases/download/v0.7.0/tree-sitter-xml.wasm",
            hash: "4878b225d80bc20e7faa2e6bba3fb79aae41291eabc72f1cf495531196758edf",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter-grammars/tree-sitter-xml/4b64dd3a03ec002258d6268d712fd93716d6ab57/queries/xml/highlights.scm",
            hash: "19ce182eb01fb055a0f01ed70217e344a96b3475faac768232cf64d93ba175bf",
        }],
        extra: "",
    },
    Grammar {
        name: "diff",
        title: "diff",
        aliases: &["patch"],
        wasm: Asset {
            url: "https://github.com/tree-sitter-grammars/tree-sitter-diff/releases/download/v0.2.0/tree-sitter-diff.wasm",
            hash: "499ee10051f1eedc93e6f464b19367f7b5a216fc06ec4902b14da848ac126219",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter-grammars/tree-sitter-diff/ada384ac7bfc1307f32de474620120add29998fb/queries/highlights.scm",
            hash: "20cb31d9a985e648f5fe951d95e3acaa3d00a3539af6973c32aabab9cc1065ea",
        }],
        extra: "",
    },
    Grammar {
        name: "make",
        title: "Makefile",
        aliases: &["makefile", "mk"],
        wasm: Asset {
            url: "https://github.com/tree-sitter-grammars/tree-sitter-make/releases/download/v1.1.1/tree-sitter-make.wasm",
            hash: "f5518aa4cecd36c8766a5e67a4c9dd40f07bdae552d8f7c74697da012eacd4cc",
        },
        queries: &[Asset {
            url: "https://raw.githubusercontent.com/tree-sitter-grammars/tree-sitter-make/5e9e8f8ff3387b0edcaa90f46ddf3629f4cfeb1d/queries/highlights.scm",
            hash: "ea2204aacf4c26829f4b638b08710eb8d9858c20176d9f3eeece7cddb4efa8df",
        }],
        extra: "",
    },
];
