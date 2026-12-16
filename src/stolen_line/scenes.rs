use std::ops::Range;

use super::Character::{Eclips, Pistache};
use super::{
    CHIP_WIDTH, CHOMP_FRAMES, Carry, Chip, Hop, Label, Pose, Rewrite, SCENE_COUNT, SLEEP_FRAMES,
    SPRITE_SIDE, Scene, Walk,
};

const REST_TOP: f32 = 26.;
const UPPER_TOP: f32 = 6.;
const OVERHEAD: (f32, f32) = ((SPRITE_SIDE - CHIP_WIDTH) / 2., 0.);
const PUSHED_LEFT: (f32, f32) = (-CHIP_WIDTH, REST_TOP);
const PUSHED_RIGHT: (f32, f32) = (SPRITE_SIDE, REST_TOP);
const ALWAYS: Range<f32> = 0.0..1.0;
const NEVER: Range<f32> = 0.0..0.0;

const WALK: Walk = Walk {
    path: &[(0., -40.)],
    faces_left: NEVER,
    hops: &[],
    poses: &[],
};
const CHIP: Chip = Chip {
    code: None,
    rest_top: REST_TOP,
    carries: &[],
    stolen: NEVER,
    rewrites: &[],
    shown: ALWAYS,
};
const LABEL: Label = Label {
    text: "",
    by: Pistache,
    top: 0.,
    shown: NEVER,
};

pub(super) static SCENES: [Scene; SCENE_COUNT] = [
    Scene {
        eclips: Walk {
            path: &[
                (0., 360.),
                (0.2, 223.),
                (0.25, 223.),
                (0.6, 103.),
                (0.62, 103.),
                (0.7, -40.),
            ],
            faces_left: ALWAYS,
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., 360.),
                (0.3, 360.),
                (0.6, 133.),
                (0.7, 60.),
                (0.86, 60.),
                (1., 360.),
            ],
            faces_left: 0.0..0.7,
            ..WALK
        },
        chips: &[Chip {
            carries: &[Carry {
                by: Eclips,
                during: 0.2..0.6,
                landing: 0.7,
                hold: OVERHEAD,
            }],
            stolen: 0.2..0.7,
            ..CHIP
        }],
        labels: &[Label {
            text: "Piii-RAWR!",
            shown: 0.75..0.86,
            ..LABEL
        }],
    },
    Scene {
        eclips: Walk {
            path: &[(0., -100.), (0.3, 163.), (0.45, 163.), (0.55, -40.)],
            faces_left: 0.45..1.0,
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., 360.),
                (0.25, 360.),
                (0.5, 260.),
                (0.75, 260.),
                (1., 360.),
            ],
            faces_left: 0.0..0.75,
            poses: &[Pose {
                during: 0.52..0.62,
                frames: &CHOMP_FRAMES,
            }],
            ..WALK
        },
        chips: &[
            CHIP,
            Chip {
                code: Some("class Main {"),
                rest_top: UPPER_TOP,
                carries: &[Carry {
                    by: Eclips,
                    during: 0.0..0.3,
                    landing: 0.35,
                    hold: OVERHEAD,
                }],
                stolen: 0.55..1.0,
                shown: 0.0..0.62,
                ..CHIP
            },
        ],
        labels: &[Label {
            text: "Croc-croc!",
            shown: 0.5..0.62,
            ..LABEL
        }],
    },
    Scene {
        eclips: Walk {
            path: &[
                (0., -40.),
                (0.3, 140.),
                (0.36, 140.),
                (0.55, 103.),
                (0.6, 103.),
                (0.68, -40.),
            ],
            faces_left: 0.36..1.0,
            ..WALK
        },
        pistache: Walk {
            path: &[(0., 360.), (0.12, 260.), (0.8, 260.), (1., 360.)],
            faces_left: 0.0..0.8,
            poses: &[Pose {
                during: 0.12..0.55,
                frames: &SLEEP_FRAMES,
            }],
            ..WALK
        },
        chips: &[Chip {
            carries: &[Carry {
                by: Eclips,
                during: 0.33..0.6,
                landing: 0.68,
                hold: OVERHEAD,
            }],
            stolen: 0.33..0.68,
            ..CHIP
        }],
        labels: &[
            Label {
                text: "z",
                top: 20.,
                shown: 0.12..0.55,
                ..LABEL
            },
            Label {
                text: "I saw that, moon cat!",
                shown: 0.55..0.75,
                ..LABEL
            },
        ],
    },
    Scene {
        eclips: Walk {
            path: &[
                (0., 360.),
                (0.08, 360.),
                (0.36, 215.),
                (0.6, 215.),
                (0.75, 360.),
            ],
            faces_left: 0.0..0.6,
            hops: &[
                Hop {
                    during: 0.6..0.65,
                    height: 3.,
                },
                Hop {
                    during: 0.65..0.7,
                    height: 3.,
                },
                Hop {
                    during: 0.7..0.75,
                    height: 3.,
                },
            ],
            ..WALK
        },
        pistache: Walk {
            path: &[(0., 360.), (0.3, 150.), (0.85, 150.), (1., 360.)],
            faces_left: 0.0..0.85,
            poses: &[Pose {
                during: 0.38..0.5,
                frames: &CHOMP_FRAMES,
            }],
            ..WALK
        },
        chips: &[
            CHIP,
            Chip {
                code: Some("import java.io.*;"),
                rest_top: UPPER_TOP,
                carries: &[Carry {
                    by: Pistache,
                    during: 0.0..0.48,
                    landing: 0.48,
                    hold: OVERHEAD,
                }],
                stolen: ALWAYS,
                shown: 0.0..0.48,
                ..CHIP
            },
        ],
        labels: &[
            Label {
                text: "Hey!",
                by: Eclips,
                shown: 0.15..0.32,
                ..LABEL
            },
            Label {
                text: "Croc-croc!",
                shown: 0.38..0.5,
                ..LABEL
            },
        ],
    },
    Scene {
        eclips: Walk {
            path: &[
                (0., 360.),
                (0.25, 252.),
                (0.3, 252.),
                (0.35, 260.),
                (0.4, 246.),
                (0.45, 258.),
                (0.5, 244.),
                (0.55, 256.),
                (0.6, 252.),
                (0.65, 252.),
                (0.85, 360.),
            ],
            faces_left: 0.0..0.62,
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., -40.),
                (0.25, 74.),
                (0.3, 74.),
                (0.35, 82.),
                (0.4, 68.),
                (0.45, 80.),
                (0.5, 66.),
                (0.55, 78.),
                (0.6, 74.),
                (0.65, 74.),
                (0.85, -40.),
            ],
            faces_left: 0.62..1.0,
            ..WALK
        },
        chips: &[Chip {
            carries: &[Carry {
                by: Eclips,
                during: 0.3..0.6,
                landing: 0.62,
                hold: PUSHED_LEFT,
            }],
            stolen: 0.3..0.6,
            rewrites: &[Rewrite {
                during: 0.3..0.6,
                text: "<<<<<<< HEAD",
            }],
            ..CHIP
        }],
        labels: &[Label {
            text: "Rawr-ebase!",
            shown: 0.4..0.55,
            ..LABEL
        }],
    },
    Scene {
        eclips: Walk {
            path: &[
                (0., -40.),
                (0.45, -40.),
                (0.5, 30.),
                (0.62, 30.),
                (0.68, -40.),
            ],
            ..WALK
        },
        pistache: Walk {
            path: &[(0., 360.), (0.25, 262.), (0.7, 262.), (0.9, 360.)],
            faces_left: 0.0..0.7,
            ..WALK
        },
        chips: &[Chip {
            rewrites: &[Rewrite {
                during: 0.33..0.55,
                text: "\u{2713} committed",
            }],
            ..CHIP
        }],
        labels: &[
            Label {
                text: "Grrr-ommit!",
                shown: 0.28..0.4,
                ..LABEL
            },
            Label {
                text: "Java is better!",
                by: Eclips,
                shown: 0.5..0.62,
                ..LABEL
            },
        ],
    },
    Scene {
        eclips: Walk {
            path: &[(0., 360.), (0.2, 163.), (0.28, 163.), (0.42, 360.)],
            faces_left: 0.0..0.28,
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., -40.),
                (0.35, -40.),
                (0.55, 163.),
                (0.75, 163.),
                (1., 360.),
            ],
            poses: &[Pose {
                during: 0.58..0.68,
                frames: &CHOMP_FRAMES,
            }],
            ..WALK
        },
        chips: &[
            CHIP,
            Chip {
                code: Some("fn review()"),
                rest_top: UPPER_TOP,
                carries: &[
                    Carry {
                        by: Eclips,
                        during: 0.0..0.2,
                        landing: 0.25,
                        hold: OVERHEAD,
                    },
                    Carry {
                        by: Pistache,
                        during: 0.72..1.0,
                        landing: 1.0,
                        hold: OVERHEAD,
                    },
                ],
                stolen: 0.0..0.66,
                rewrites: &[Rewrite {
                    during: 0.0..0.66,
                    text: "\u{2212} fn reveiw()",
                }],
                ..CHIP
            },
        ],
        labels: &[Label {
            text: "Croc-croc!",
            shown: 0.58..0.68,
            ..LABEL
        }],
    },
    Scene {
        eclips: Walk {
            path: &[
                (0., 360.),
                (0.2, 262.),
                (0.25, 262.),
                (0.4, 64.),
                (0.5, -40.),
            ],
            faces_left: ALWAYS,
            hops: &[Hop {
                during: 0.25..0.4,
                height: 14.,
            }],
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., 360.),
                (0.35, 360.),
                (0.5, 262.),
                (0.55, 262.),
                (0.72, 64.),
                (0.85, -40.),
            ],
            faces_left: ALWAYS,
            hops: &[Hop {
                during: 0.55..0.72,
                height: 7.,
            }],
            ..WALK
        },
        chips: &[CHIP],
        labels: &[Label {
            text: "Hup!",
            shown: 0.55..0.65,
            ..LABEL
        }],
    },
    Scene {
        eclips: Walk {
            path: &[
                (0., 360.),
                (0.08, 300.),
                (0.14, 300.),
                (0.2, 360.),
                (0.3, 360.),
                (0.36, 296.),
                (0.42, 296.),
                (0.48, 360.),
                (0.55, 360.),
                (1., -40.),
            ],
            faces_left: ALWAYS,
            ..WALK
        },
        pistache: Walk {
            path: &[(0., -40.), (0.3, -40.), (0.9, 360.)],
            ..WALK
        },
        chips: &[CHIP],
        labels: &[],
    },
    Scene {
        eclips: Walk {
            path: &[
                (0., -40.),
                (0.4, -40.),
                (0.55, 163.),
                (0.62, 163.),
                (0.85, -40.),
            ],
            faces_left: 0.62..1.0,
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., 360.),
                (0.2, 163.),
                (0.26, 163.),
                (0.4, 260.),
                (0.65, 260.),
                (0.95, -40.),
            ],
            faces_left: ALWAYS,
            ..WALK
        },
        chips: &[
            CHIP,
            Chip {
                code: Some("fn rawr()"),
                rest_top: UPPER_TOP,
                carries: &[
                    Carry {
                        by: Pistache,
                        during: 0.0..0.2,
                        landing: 0.25,
                        hold: OVERHEAD,
                    },
                    Carry {
                        by: Eclips,
                        during: 0.62..1.0,
                        landing: 1.0,
                        hold: OVERHEAD,
                    },
                ],
                stolen: 0.58..1.0,
                ..CHIP
            },
        ],
        labels: &[Label {
            text: "Rawr!",
            shown: 0.62..0.75,
            ..LABEL
        }],
    },
    Scene {
        eclips: Walk {
            path: &[
                (0., -40.),
                (0.12, -40.),
                (0.3, 60.),
                (0.45, 60.),
                (0.6, -40.),
            ],
            faces_left: 0.45..1.0,
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., 360.),
                (0.3, 360.),
                (0.48, 262.),
                (0.8, 262.),
                (0.95, 360.),
            ],
            faces_left: 0.0..0.8,
            poses: &[Pose {
                during: 0.54..0.6,
                frames: &CHOMP_FRAMES,
            }],
            ..WALK
        },
        chips: &[Chip {
            stolen: 0.1..0.6,
            rewrites: &[
                Rewrite {
                    during: 0.1..0.6,
                    text: "\u{2717} test review",
                },
                Rewrite {
                    during: 0.6..0.8,
                    text: "\u{2713} test review",
                },
            ],
            ..CHIP
        }],
        labels: &[
            Label {
                text: "Not my code!",
                by: Eclips,
                shown: 0.3..0.45,
                ..LABEL
            },
            Label {
                text: "Grrr\u{2026}",
                shown: 0.48..0.56,
                ..LABEL
            },
        ],
    },
    Scene {
        eclips: Walk {
            path: &[(0., -40.), (0.1, -40.), (0.55, 250.), (0.8, 400.)],
            ..WALK
        },
        pistache: Walk {
            path: &[(0., -90.), (0.1, -90.), (0.55, 190.), (0.75, 400.)],
            ..WALK
        },
        chips: &[CHIP],
        labels: &[
            Label {
                text: "Java is faster!",
                by: Eclips,
                shown: 0.3..0.5,
                ..LABEL
            },
            Label {
                text: "Piii-RAWR!",
                shown: 0.55..0.68,
                ..LABEL
            },
        ],
    },
    Scene {
        eclips: Walk {
            path: &[(0., 360.), (0.75, -40.)],
            faces_left: ALWAYS,
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., 360.),
                (0.2, 360.),
                (0.45, 200.),
                (0.55, 200.),
                (0.95, -40.),
            ],
            faces_left: ALWAYS,
            ..WALK
        },
        chips: &[
            CHIP,
            Chip {
                rest_top: UPPER_TOP,
                carries: &[Carry {
                    by: Eclips,
                    during: ALWAYS,
                    landing: 1.0,
                    hold: OVERHEAD,
                }],
                rewrites: &[Rewrite {
                    during: ALWAYS,
                    text: "\u{2615} java",
                }],
                ..CHIP
            },
        ],
        labels: &[Label {
            text: "Java? Ew.",
            shown: 0.45..0.6,
            ..LABEL
        }],
    },
    Scene {
        eclips: Walk {
            path: &[
                (0., 360.),
                (0.15, 252.),
                (0.2, 252.),
                (0.45, -6.),
                (0.5, -40.),
            ],
            faces_left: ALWAYS,
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., -184.),
                (0.45, -184.),
                (0.75, 74.),
                (0.85, 74.),
                (1., -40.),
            ],
            faces_left: 0.85..1.0,
            ..WALK
        },
        chips: &[Chip {
            carries: &[
                Carry {
                    by: Eclips,
                    during: 0.2..0.45,
                    landing: 0.45,
                    hold: PUSHED_LEFT,
                },
                Carry {
                    by: Pistache,
                    during: 0.45..0.75,
                    landing: 0.75,
                    hold: PUSHED_RIGHT,
                },
            ],
            ..CHIP
        }],
        labels: &[
            Label {
                text: "Mine now.",
                by: Eclips,
                shown: 0.22..0.32,
                ..LABEL
            },
            Label {
                text: "Rawr.",
                shown: 0.76..0.85,
                ..LABEL
            },
        ],
    },
    Scene {
        eclips: Walk {
            path: &[(0., -40.), (0.2, 74.), (0.35, 74.), (0.5, -40.)],
            faces_left: 0.35..1.0,
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., 360.),
                (0.35, 360.),
                (0.55, 262.),
                (0.8, 262.),
                (0.95, 360.),
            ],
            faces_left: 0.0..0.8,
            poses: &[Pose {
                during: 0.58..0.7,
                frames: &CHOMP_FRAMES,
            }],
            ..WALK
        },
        chips: &[
            CHIP,
            Chip {
                rest_top: UPPER_TOP,
                stolen: 0.6..0.7,
                shown: 0.28..0.7,
                ..CHIP
            },
        ],
        labels: &[
            Label {
                text: "Copy!",
                by: Eclips,
                shown: 0.22..0.32,
                ..LABEL
            },
            Label {
                text: "Croc-croc!",
                shown: 0.58..0.7,
                ..LABEL
            },
        ],
    },
    Scene {
        eclips: Walk {
            path: &[(0., 360.), (0.2, 240.), (0.4, 240.), (0.55, 360.)],
            faces_left: 0.0..0.4,
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., -40.),
                (0.45, -40.),
                (0.62, 74.),
                (0.8, 74.),
                (0.95, -40.),
            ],
            faces_left: 0.8..1.0,
            poses: &[Pose {
                during: 0.65..0.75,
                frames: &CHOMP_FRAMES,
            }],
            ..WALK
        },
        chips: &[
            CHIP,
            Chip {
                code: Some("// TODO: java"),
                rest_top: UPPER_TOP,
                stolen: 0.66..0.72,
                rewrites: &[
                    Rewrite {
                        during: 0.25..0.28,
                        text: "+ //",
                    },
                    Rewrite {
                        during: 0.28..0.31,
                        text: "+ // TODO",
                    },
                    Rewrite {
                        during: 0.31..0.34,
                        text: "+ // TODO:",
                    },
                ],
                shown: 0.25..0.72,
                ..CHIP
            },
        ],
        labels: &[Label {
            text: "Croc-croc!",
            shown: 0.65..0.75,
            ..LABEL
        }],
    },
    Scene {
        eclips: Walk {
            path: &[(0., -40.), (0.3, 140.), (0.62, 140.), (0.75, -40.)],
            faces_left: 0.62..1.0,
            ..WALK
        },
        pistache: Walk {
            path: &[(0., 360.), (0.3, 186.), (0.62, 186.), (0.75, 360.)],
            faces_left: 0.0..0.62,
            ..WALK
        },
        chips: &[CHIP],
        labels: &[
            Label {
                text: "Truce?",
                by: Eclips,
                shown: 0.33..0.45,
                ..LABEL
            },
            Label {
                text: "Never!",
                shown: 0.47..0.6,
                ..LABEL
            },
        ],
    },
    Scene {
        eclips: Walk {
            path: &[(0., 360.), (0.2, 252.), (0.35, 252.), (0.5, 360.)],
            faces_left: 0.0..0.35,
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., -40.),
                (0.4, -40.),
                (0.6, 74.),
                (0.78, 74.),
                (0.92, -40.),
            ],
            faces_left: 0.78..1.0,
            ..WALK
        },
        chips: &[Chip {
            stolen: 0.25..0.68,
            rewrites: &[Rewrite {
                during: 0.25..0.68,
                text: "\u{2212} void review()",
            }],
            ..CHIP
        }],
        labels: &[
            Label {
                text: "Better.",
                by: Eclips,
                shown: 0.26..0.36,
                ..LABEL
            },
            Label {
                text: "Rawr-evert!",
                shown: 0.6..0.72,
                ..LABEL
            },
        ],
    },
    Scene {
        eclips: WALK,
        pistache: Walk {
            path: &[(0., -40.), (0.8, 360.)],
            hops: &[Hop {
                during: 0.35..0.4,
                height: 4.,
            }],
            ..WALK
        },
        chips: &[CHIP],
        labels: &[Label {
            text: "Pistaaache!",
            shown: 0.35..0.55,
            ..LABEL
        }],
    },
    Scene {
        eclips: Walk {
            path: &[(0., -40.), (0.2, 140.), (0.25, 140.), (0.45, -40.)],
            faces_left: 0.25..1.0,
            ..WALK
        },
        pistache: Walk {
            path: &[
                (0., 360.),
                (0.1, 260.),
                (0.45, 260.),
                (0.6, -40.),
                (0.68, -40.),
                (0.8, 163.),
                (0.88, 163.),
                (1., 360.),
            ],
            faces_left: 0.0..0.68,
            poses: &[Pose {
                during: 0.1..0.4,
                frames: &SLEEP_FRAMES,
            }],
            ..WALK
        },
        chips: &[Chip {
            carries: &[
                Carry {
                    by: Eclips,
                    during: 0.22..0.6,
                    landing: 0.6,
                    hold: OVERHEAD,
                },
                Carry {
                    by: Pistache,
                    during: 0.6..0.8,
                    landing: 0.84,
                    hold: OVERHEAD,
                },
            ],
            stolen: 0.22..0.82,
            ..CHIP
        }],
        labels: &[
            Label {
                text: "z",
                top: 20.,
                shown: 0.1..0.4,
                ..LABEL
            },
            Label {
                text: "Thief! Merge conflict!",
                shown: 0.4..0.5,
                ..LABEL
            },
        ],
    },
];
