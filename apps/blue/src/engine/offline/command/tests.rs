use super::*;
use blue_data::project::ProjectDocument;

fn plan(settings: &DiskOutput, properties: &ProjectProperties, path: &str) -> RenderPlan {
    let (_, format) = settings.output(Path::new(path), false).unwrap();
    settings.plan(properties, format, false).unwrap()
}

fn properties(advanced: &str) -> ProjectProperties {
    let mut document = ProjectDocument::default();
    let seed = include_str!("../../../../samples/NewProject.blue");
    assert!(document.load_xml(seed, "New Project", "new-project").ok);
    let mut properties = document.project_properties().unwrap();
    properties.disk_amps = true;
    properties.disk_range = true;
    properties.disk_warnings = true;
    properties.disk_benchmark = true;
    properties.disk_advanced = advanced.into();
    properties
}

#[test]
fn normal_mode_orders_flags_message_level_and_advanced_options() {
    let mut settings = DiskOutput::default();
    let defaults = plan(&settings, &properties(""), "/tmp/out.wav");
    assert_eq!(defaults.args, ["--format=wav:short", "-R", "-d", "-m135"]);
    assert_eq!(defaults.resolved.unwrap().container, Container::Wav);

    settings.peak = false;
    settings.dither = true;
    // The program's advanced value only seeds new projects.
    settings.advanced = "--program-only".into();
    let advanced = plan(
        &settings,
        &properties("--env:MY_VAR=1 -b1024"),
        "/tmp/out.wav",
    );
    assert_eq!(
        advanced.args,
        [
            "--format=wav:short",
            "-K",
            "-Z",
            "-R",
            "-d",
            "-m135",
            "--env:MY_VAR=1",
            "-b1024"
        ]
    );
    assert_eq!(advanced.resolved, defaults.resolved);

    settings = DiskOutput {
        rewrite_header: false,
        displays_disabled: false,
        ..Default::default()
    };
    let mut quiet = properties("");
    quiet.disk_amps = false;
    quiet.disk_range = false;
    quiet.disk_warnings = false;
    quiet.disk_benchmark = false;
    assert_eq!(
        plan(&settings, &quiet, "/tmp/out.wav").args,
        ["--format=wav:short", "-m0"]
    );
}

#[test]
fn message_level_bits() {
    let mut value = properties("");
    assert_eq!(message_level(&value), 135);
    value.disk_benchmark = false;
    assert_eq!(message_level(&value), 7);
    value.disk_amps = false;
    assert_eq!(message_level(&value), 6);
}

#[test]
fn every_container_and_sample_pair_matches_the_verified_matrix() {
    let supported = [
        (Container::Wav, "alaw ulaw uchar float short long 24bit"),
        (
            Container::Aiff,
            "alaw ulaw schar uchar float short long 24bit",
        ),
        (Container::Au, "alaw ulaw schar float short long 24bit"),
        (
            Container::Raw,
            "alaw ulaw schar uchar float short long 24bit",
        ),
        (Container::Ircam, "alaw ulaw float short long"),
        (Container::W64, "alaw ulaw uchar float short long 24bit"),
        (Container::Wavex, "alaw ulaw uchar float short long 24bit"),
        (Container::Sd2, "schar short long 24bit"),
        (Container::Flac, "schar short 24bit"),
        (
            Container::Ogg,
            "alaw ulaw schar uchar float short long 24bit",
        ),
    ];
    for (container, samples) in supported {
        for sample in SampleFormat::ALL {
            let allowed = samples.split(' ').any(|name| name == sample.flag());
            assert_eq!(
                container.supports(sample),
                allowed,
                "{container:?} {sample:?}"
            );
            let settings = DiskOutput {
                format: container,
                sample,
                ..Default::default()
            };
            let available = container != Container::Sd2 || cfg!(target_os = "macos");
            assert_eq!(settings.validate().is_ok(), allowed && available);
            if allowed && available {
                let expected = if container == Container::Ogg {
                    "vorbis"
                } else {
                    sample.flag()
                };
                let path = format!("/tmp/out.{}", container.extension());
                assert_eq!(
                    plan(&settings, &properties(""), &path).args[0],
                    format!("--format={}:{expected}", container.flag())
                );
            }
        }
        assert_eq!(serde_json::to_value(container).unwrap(), container.label());
    }
    for sample in SampleFormat::ALL {
        assert_eq!(serde_json::to_value(sample).unwrap(), sample.label());
    }
}

#[test]
fn validation_checks_the_pair_only_when_both_flags_are_enabled() {
    let mut settings = DiskOutput {
        format: Container::Flac,
        sample: SampleFormat::Float,
        ..Default::default()
    };
    let error = settings.validate().unwrap_err();
    for part in ["Disk Render", "FLAC", "FLOAT"] {
        assert!(error.contains(part), "{error}");
    }
    settings.sample_enabled = false;
    settings.validate().unwrap();
    settings.sample_enabled = true;
    settings.format_enabled = false;
    settings.validate().unwrap();
    // The setting still conflicts with a name that selects the container.
    assert!(settings.output(Path::new("take.flac"), false).is_err());

    for bad in ["-a \"b", "-d\n-b1"] {
        let settings = DiskOutput {
            advanced: bad.into(),
            ..Default::default()
        };
        assert!(settings.validate().is_err(), "{bad:?}");
    }
    for bad in [
        "open 'x",
        "$outfile",
        "/bin/$outfile.sh x",
        "open\t$outfile",
    ] {
        let settings = DiskOutput {
            open_command: bad.into(),
            ..Default::default()
        };
        assert!(settings.validate().is_err(), "{bad:?}");
    }
}

#[test]
fn format_selection_follows_the_extension_then_the_setting() {
    let resolve = |format_enabled, format, name: &str| {
        let settings = DiskOutput {
            format_enabled,
            format,
            ..Default::default()
        };
        let (path, resolved) = settings.output(Path::new(name), false).unwrap();
        (path, resolved.container)
    };
    for (extension, container) in [
        ("WAV", Container::Wav),
        ("wavex", Container::Wavex),
        ("aif", Container::Aiff),
        ("Aiff", Container::Aiff),
        ("aifc", Container::Aiff),
        ("au", Container::Au),
        ("raw", Container::Raw),
        ("ircam", Container::Ircam),
        ("w64", Container::W64),
        ("flac", Container::Flac),
        ("ogg", Container::Ogg),
    ] {
        let name = format!("take.{extension}");
        assert_eq!(
            resolve(true, Container::Au, &name),
            (PathBuf::from(&name), container)
        );
    }
    assert_eq!(resolve(true, Container::Wavex, "a.wav").1, Container::Wavex);
    assert_eq!(resolve(false, Container::Wavex, "a.wav").1, Container::Wav);
    assert_eq!(
        resolve(true, Container::Wavex, "a"),
        (PathBuf::from("a.wav"), Container::Wavex)
    );
    assert_eq!(
        resolve(true, Container::Aiff, "a"),
        (PathBuf::from("a.aiff"), Container::Aiff)
    );
    assert_eq!(
        resolve(false, Container::Aiff, "a"),
        (PathBuf::from("a.wav"), Container::Wav)
    );
    assert_eq!(
        resolve(true, Container::Flac, "a.v2"),
        (PathBuf::from("a.v2"), Container::Flac)
    );
}

#[test]
fn play_always_writes_a_readable_wav() {
    let mut settings = DiskOutput {
        format: Container::Wavex,
        ..Default::default()
    };
    for name in ["a", "a.WAV"] {
        let (path, format) = settings.output(Path::new(name), true).unwrap();
        assert_eq!(format.container, Container::Wav);
        assert!(
            path.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case("wav"))
        );
    }
    for name in ["a.aiff", "a.wavex", "a.v2"] {
        assert!(settings.output(Path::new(name), true).is_err(), "{name}");
    }
    settings.format = Container::Aiff;
    for sample in [SampleFormat::Alaw, SampleFormat::Ulaw, SampleFormat::Schar] {
        settings.sample = sample;
        assert!(settings.output(Path::new("a"), true).is_err());
    }
}

#[test]
fn override_replaces_program_flags_and_takes_the_last_output() {
    let text = "/usr/local/bin/csound --format=flac -m0 -i in.wav -o first.wav \
                -osecond.wav --output=\"renders/final mix.flac\"";
    let (plan, destination) = plan_override(&properties(text), "", false).unwrap();
    assert_eq!(plan.args, ["--format=flac", "-m0", "-i", "in.wav"]);
    assert_eq!(plan.resolved.unwrap().container, Container::Flac);
    assert_eq!(destination, "renders/final mix.flac");

    let (plan, destination) =
        plan_override(&properties("  "), "CSOUND.EXE -Wdo dacapo.wav", false).unwrap();
    assert_eq!(plan.args, ["-Wd"]);
    assert_eq!(destination, "dacapo.wav");

    let (_, destination) = plan_override(&properties("-o take"), "", true).unwrap();
    assert_eq!(destination, "take.wav");
    assert!(plan_override(&properties("-o take.flac"), "", true).is_err());
}

#[test]
fn override_reads_output_flags_inside_clusters_like_csound() {
    for (text, args) in [
        ("-m0do out.wav", vec!["-m0d"]),
        ("-Do out.wav", vec!["-D"]),
        ("-Wdb128oout.wav", vec!["-Wdb128"]),
        ("-H1o out.wav", vec!["-H1"]),
        ("-o first.wav -m0o out.wav", vec!["-m0"]),
        ("-o first.wav -t60.5o out.wav", vec!["-t60.5"]),
        ("-v0x1fo out.wav", vec!["-v0x1f"]),
        ("-m-1o out.wav", vec!["-m-1"]),
        ("-iforo.wav -o out.wav", vec!["-iforo.wav"]),
        ("-+rtaudio=null -o out.wav", vec!["-+rtaudio=null"]),
    ] {
        let (plan, destination) = plan_override(&properties(text), "", false).unwrap();
        assert_eq!(plan.args, args, "{text}");
        assert_eq!(destination, "out.wav", "{text}");
    }
}

#[test]
fn play_refuses_known_unplayable_project_options() {
    let settings = DiskOutput::default();
    let (_, format) = settings.output(Path::new("/tmp/out.wav"), true).unwrap();
    for (text, playable) in [
        ("", true),
        ("-b128 --env:AAA=u", true),
        ("--format=wav:24bit", true),
        ("-A -W", true),
        ("-a -f", true),
        ("-A", false),
        ("-dA", false),
        ("-h", false),
        ("-a", false),
        ("--format=flac", false),
        ("--format=wav:alaw", false),
        ("--ogg", false),
        ("--format=wavex", true),
        ("--format=wavex:24bit", false),
        ("--format=wavex -f", false),
        ("-t60.5A", false),
    ] {
        let options = properties(text);
        assert_eq!(
            settings.plan(&options, format, true).is_ok(),
            playable,
            "{text}"
        );
        assert!(settings.plan(&options, format, false).is_ok(), "{text}");
        let options = properties(&format!("{text} -o out.wav"));
        assert_eq!(
            plan_override(&options, "", true).is_ok(),
            playable,
            "{text}"
        );
    }
    let float = Format {
        sample: Some(SampleFormat::Float),
        ..format
    };
    let wavex = properties("--format=wavex");
    assert!(settings.plan(&wavex, float, true).is_err());
    assert!(settings.plan(&properties("-b128"), float, true).is_ok());
}

#[test]
fn override_refuses_missing_and_realtime_outputs_and_open_quotes() {
    for text in [
        "-d -m0",
        "-o",
        "-o -d",
        "--output=",
        "-o dac",
        "-odac1",
        "-o dac:hw:0",
        "-o devaudio",
        "-o stdout",
        "-o null",
        "-o -",
        "-o \"|aplay\"",
        "-o a.wav -odac",
        "-o \"a.wav",
    ] {
        assert!(
            plan_override(&properties(text), "", false).is_err(),
            "{text}"
        );
    }
    for name in ["dacapo.wav", "dac.wav", "nullify.wav", "-o.wav"] {
        let text = format!("--output={name}");
        assert_eq!(
            plan_override(&properties(&text), "", false).unwrap().1,
            name
        );
    }
}

#[test]
fn relative_override_destinations_need_a_project_directory() {
    let directory = std::env::temp_dir();
    let absolute = directory.join("a.wav");
    assert_eq!(
        resolve_destination(absolute.to_str().unwrap(), None).unwrap(),
        absolute
    );
    assert_eq!(
        resolve_destination("a.wav", Some(&directory)).unwrap(),
        absolute
    );
    assert!(resolve_destination("a.wav", None).is_err());
}

#[test]
fn quoting_keeps_backslashes_and_joins_words() {
    assert_eq!(
        tokenize(r#" --name="a b" 'c d'e "" C:\x\y.wav "#).unwrap(),
        ["--name=a b", "c de", r"C:\x\y.wav"]
    );
    assert!(tokenize("'a").is_err());
}

#[test]
fn open_command_expands_every_argument_occurrence() {
    for unset in ["", "   ", " command $outfile "] {
        assert_eq!(OpenCommand::parse(unset).unwrap(), None);
    }
    let command = OpenCommand::parse(r#""/My Apps/edit" -f $outfile --log=$outfile.$outfile"#)
        .unwrap()
        .unwrap();
    assert_eq!(command.program, "/My Apps/edit");
    assert_eq!(
        command.arguments(Path::new("/a b/c.wav")),
        ["-f", "/a b/c.wav", "--log=/a b/c.wav./a b/c.wav"]
    );
}

#[cfg(unix)]
#[test]
fn open_command_passes_non_utf8_paths_unchanged() {
    use std::os::unix::ffi::OsStrExt;
    let path = Path::new(OsStr::from_bytes(b"/tmp/\xff.wav"));
    let command = OpenCommand::parse("edit $outfile").unwrap().unwrap();
    assert_eq!(command.arguments(path), [path.as_os_str()]);
}

#[test]
fn project_advanced_text_may_span_lines() {
    let settings = DiskOutput::default();
    let format = settings.output(Path::new("a.wav"), false).unwrap().1;
    let plan = |text| settings.plan(&properties(text), format, false).unwrap();
    assert_eq!(plan("-Z\n--limiter\r\n-3"), plan("-Z --limiter -3"));
}

#[test]
fn advanced_encodings_preserve_double_and_vorbis() {
    for (flag, container, sample) in [
        (
            "--format=wav:double",
            Container::Wav,
            Some(SampleFormat::Double),
        ),
        ("--format=ogg:vorbis", Container::Ogg, None),
    ] {
        let wanted = Some(Format { container, sample });
        assert_eq!(
            plan(&DiskOutput::default(), &properties(flag), "out.wav").resolved,
            wanted
        );
        let (override_plan, _) =
            plan_override(&properties(&format!("{flag} -o out.wav")), "", false).unwrap();
        assert_eq!(override_plan.resolved, wanted);
    }
}
