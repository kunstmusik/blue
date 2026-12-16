# Factory example playback verification on December 10, 2026

**Historical results.** The comparison used the example revisions recorded in `be716dd8c`.
On December 13, the following ten projects and their bundled copies were restored to
their pre-test versions from `c32328ec9`. The measurements below do not qualify those restored files.

| Restored projects | Differences in the tested versions |
| --- | --- |
| Brian Wong’s FMbot-00 and TritiumTea | Renamed the Csound label `continue` to `continue_note`. |
| Dave Seidel’s Aurora and three Cloud Studies | Inserted a comma in the GEN09 argument list. |
| mikelsonPmask | Changed the snare target from instrument 34 to 25. |
| external_commonMusic, external_commonMusic2 and external_commonMusic3 | Ported generators to SBCL and Common Music 2. The second example also gained a playback orchestra. |

The comparison measured ordinary and Shared playback of the same input. It did not
compare these adaptations with the authors’ originals or with a disk render.

## Historical run

All 67 source and all 67 bundled projects loaded with Blue’s normal project loader and passed sample-for-sample playback on macOS arm64 on December 10, 2026. Each comparison used the ordinary realtime CSD with its host automation and the Shared project-audio path. Both masters were captured from the native engine through natural completion using the authored sample rate and control period. Loop-enabled projects were played through one traversal. All 134 Scores produced audible output.

The source suite matched 588,277,398 frames and 1,176,554,796 channel samples. The bundled suite matched 588,277,398 frames and 1,176,554,796 channel samples. The authored stereo rates were 24,000, 41,000, 44,100, 48,000, 96,000 Hz.

The loader reported historical format warnings, most often Tracker cell counts and legacy ruler intervals. The corresponding projects loaded and passed the audio comparison.

Focused reruns used the same verification binary for projects with authored randomness and for nGen after the Docker service was restored.

Stock double Csound 7.0 commit `67fc4649e57396bebae029249e789911b6483981` reported an available Score host. The tested Blue Engine reported `dirty:c32328ec9e1b84b4193234e85edbf55b0b720915` and SHA-256 `115edd9f10306ebec8982b94e6333e9397e7c5c136992b81df5cba5d107f9667`. The Csound library SHA-256 was `54f8dd8946654a453830754e03960e902d8e4f6f91db4fd5e829d43e66c34ce1`. The generator environment included nGen 2.1.1, AthenaCL on Python 3.9.6, and Common Music on SBCL 2.6.11. See the [test and generator setup](quickstart.md#factory-example-generators).

Peak is the maximum absolute sample in the native project’s amplitude units. Verification used seed 8675309 where listed. The Csound and AthenaCL cases with time-based seeds also produced audible output with their authored seeds.

Hidden Laws also played audibly to natural completion with its authored Clojure onset jitter in both inventories. The source runs produced 20,944,896 ordinary and 20,944,960 Shared frames. The bundled runs produced 20,945,216 ordinary and 20,945,280 Shared frames. Both inventories matched at 20,945,152 frames with a controlled generator seed.

## Source examples

| Project | Hz | Channels | Frames | Peak | Verification seed |
| --- | ---: | ---: | ---: | ---: | --- |
| `features/automation1.blue` | 48,000 | 2 | 288,000 | 4718.52674 | — |
| `features/blueLiveMidi.blue` | 44,100 | 2 | 298,364 | 3664.2278 | — |
| `features/mixer.blue` | 48,000 | 2 | 192,000 | 17732.9803 | — |
| `features/soundObjectLibrary_twelveTone.blue` | 44,100 | 2 | 872,846 | 17825.2639 | Jython |
| `general/clojure-piano-phase.blue` | 48,000 | 2 | 8,493,120 | 1.0992585 | Csound |
| `general/patternsLayerGroupExample.blue` | 44,100 | 2 | 4,226,448 | 1.02164745 | Csound |
| `noteProcessors/pythonProcessor.blue` | 48,000 | 2 | 96,000 | 9993.03486 | Jython |
| `pieces/brianWong/FMbot-00.blue` | 44,100 | 2 | 5,380,200 | 21204.2761 | Csound |
| `pieces/brianWong/Falltan.blue` | 48,000 | 2 | 4,651,650 | 0.508263705 | Csound |
| `pieces/brianWong/Pythongorean Wanderers.blue` | 44,100 | 2 | 2,712,160 | 14570.9265 | Jython |
| `pieces/brianWong/Slendronica#1.blue` | 44,100 | 2 | 5,916,000 | 43465.7561 | Jython |
| `pieces/brianWong/Tintinnabulation#1.blue` | 44,100 | 2 | 8,463,800 | 12456.0426 | — |
| `pieces/brianWong/Tintinnabulation#2.blue` | 44,100 | 2 | 8,459,600 | 17533.9376 | — |
| `pieces/brianWong/TritiumTea.blue` | 48,000 | 2 | 7,080,000 | 0.430101718 | — |
| `pieces/brianWong/Tutunwun.blue` | 24,000 | 2 | 3,143,678 | 0.970762646 | Jython |
| `pieces/brianWong/syzygr/syzygyr.blue` | 24,000 | 2 | 2,088,000 | 1.25101605 | — |
| `pieces/daveSeidel/01_theGeminiNebula/GeminiNebula.blue` | 48,000 | 2 | 21,600,000 | 25523.0479 | — |
| `pieces/daveSeidel/02_timewaveCanon/TimewaveCanon.blue` | 44,100 | 2 | 13,190,608 | 7988.46175 | — |
| `pieces/daveSeidel/03_Owllight/Owllight.blue` | 44,100 | 2 | 18,522,000 | 19573.5177 | Jython |
| `pieces/daveSeidel/04_Palimpsest/Palimpsest.blue` | 44,100 | 2 | 28,797,300 | 23013.6881 | Jython |
| `pieces/daveSeidel/05_Aurora/Aurora.blue` | 44,100 | 2 | 8,114,400 | 9594.68311 | — |
| `pieces/daveSeidel/06_SecondSleep/SecondSleep.blue` | 44,100 | 2 | 20,878,200 | 27288.5691 | — |
| `pieces/daveSeidel/07_UnstillLight/UnstillLight.blue` | 44,100 | 2 | 20,682,900 | 31439.5956 | — |
| `pieces/daveSeidel/08_herald/Herald.blue` | 44,100 | 2 | 42,468,300 | 35117.9109 | Csound |
| `pieces/daveSeidel/09_gyre/Gyre.blue` | 44,100 | 2 | 36,338,400 | 0.959055914 | — |
| `pieces/daveSeidel/10_CloudStudies/centaur-pelog_cloud_study.blue` | 41,000 | 2 | 14,555,000 | 1.10455764 | — |
| `pieces/daveSeidel/10_CloudStudies/meta-slendro_cloud_study_1.blue` | 41,000 | 2 | 14,432,000 | 1.2385517 | — |
| `pieces/daveSeidel/10_CloudStudies/meta-slendro_cloud_study_2.blue` | 41,000 | 2 | 14,432,000 | 1.29513418 | — |
| `pieces/daveSeidel/11_DriftStudyIII/DriftStudyIII.blue` | 44,100 | 2 | 18,654,300 | 0.85494727 | — |
| `pieces/daveSeidel/12_AnsibleCathedral/ansible_cathedral.blue` | 44,100 | 2 | 21,520,800 | 0.918494982 | Csound |
| `pieces/daveSeidel/13_Triune/disquiet0062-lifeofsine.blue` | 96,000 | 2 | 23,040,000 | 0.875907733 | — |
| `pieces/stevenYi/01_onTheSensationsOfTone/onTheSensationsOfTone_final.blue` | 48,000 | 2 | 17,296,000 | 16093.7508 | Jython |
| `pieces/stevenYi/02_etude/etude_part1.blue` | 48,000 | 2 | 16,548,000 | 17252.0265 | Jython |
| `pieces/stevenYi/02_etude/etude_part2.blue` | 48,000 | 2 | 13,896,000 | 25168.3009 | Jython |
| `pieces/stevenYi/02_etude/etude_part3.blue` | 48,000 | 2 | 12,240,000 | 14857.2147 | Jython |
| `pieces/stevenYi/02_etude/etude_part4.blue` | 48,000 | 2 | 14,088,000 | 35995.0918 | Jython |
| `pieces/stevenYi/03_distantStars/distantStars.blue` | 48,000 | 2 | 15,856,000 | 20261.8031 | Jython |
| `pieces/stevenYi/04_phenomena/phenomena.blue` | 48,000 | 2 | 18,506,000 | 25943.0678 | Jython |
| `pieces/stevenYi/05_reminiscences/reminiscences.blue` | 44,100 | 2 | 14,181,830 | 19254.5368 | Jython |
| `pieces/stevenYi/06_theLivingOcean/the_living_ocean.blue` | 44,100 | 2 | 13,932,480 | 0.303790719 | Csound, Jython |
| `pieces/stevenYi/07_timeSphere/timeSphere.blue` | 44,100 | 2 | 18,676,352 | 0.707892274 | Csound, Jython |
| `pieces/stevenYi/08_transit/transit.blue` | 44,100 | 2 | 2,332,672 | 0.512389466 | Csound |
| `pieces/stevenYi/09_hidden_laws/hidden_laws.blue` | 44,100 | 2 | 20,945,152 | 0.536394805 | Clojure |
| `scripting/feldman.blue` | 48,000 | 2 | 1,948,800 | 6901.26865 | Jython |
| `scripting/mikelsonPmask.blue` | 44,100 | 2 | 1,325,067 | 67500.7029 | — |
| `soundObjects/clojureSoundObject.blue` | 44,100 | 2 | 1,336,096 | 0.821114201 | Csound |
| `soundObjects/external_AthenaCL1.blue` | 48,000 | 2 | 2,098,048 | 3.9224888 | Python |
| `soundObjects/external_AthenaCL2.blue` | 48,000 | 2 | 1,085,824 | 2.65774307 | Python |
| `soundObjects/external_AthenaCL3.blue` | 48,000 | 2 | 1,008,000 | 0.534606613 | Python |
| `soundObjects/external_AthenaCL4.blue` | 48,000 | 2 | 1,920,032 | 0.842039839 | Python |
| `soundObjects/external_commonMusic.blue` | 44,100 | 2 | 3,156,596 | 50170.6782 | — |
| `soundObjects/external_commonMusic2.blue` | 44,100 | 2 | 793,800 | 2457.51812 | — |
| `soundObjects/external_commonMusic3.blue` | 44,100 | 2 | 441,000 | 30502.0443 | — |
| `soundObjects/external_ngen1a.blue` | 48,000 | 2 | 961,536 | 25917.6197 | — |
| `soundObjects/external_ngen1b.blue` | 48,000 | 2 | 961,536 | 33789.5363 | — |
| `soundObjects/lineObject.blue` | 44,100 | 2 | 385,186 | 16257.1768 | — |
| `soundObjects/lineObject2.blue` | 44,100 | 2 | 914,386 | 10360.2325 | — |
| `soundObjects/objectBuilder.blue` | 44,100 | 2 | 310,770 | 10611.9906 | — |
| `soundObjects/objectBuilder2.blue` | 44,100 | 2 | 1,496,752 | 24158.5561 | Jython |
| `soundObjects/patternObject.blue` | 48,000 | 2 | 622,700 | 19200.4296 | — |
| `soundObjects/pianoRoll.blue` | 44,100 | 2 | 705,600 | 14894.0267 | — |
| `soundObjects/tracker.blue` | 48,000 | 2 | 2,160,000 | 33630.8295 | — |
| `techniques/pvoc.blue` | 48,000 | 2 | 1,570,496 | 19329.2071 | — |
| `techniques/pvoc2.blue` | 48,000 | 2 | 1,066,880 | 38228.0141 | — |
| `techniques/surfaces.blue` | 48,000 | 2 | 2,605,328 | 28225.1928 | Jython |
| `techniques/tapePiece.blue` | 44,100 | 2 | 366,369 | 36867.5665 | — |
| `techniques/twelveTone.blue` | 48,000 | 2 | 950,036 | 17837.752 | Jython |

## Bundled examples

| Project | Hz | Channels | Frames | Peak | Verification seed |
| --- | ---: | ---: | ---: | ---: | --- |
| `features/automation1.blue` | 48,000 | 2 | 288,000 | 4718.52674 | — |
| `features/blueLiveMidi.blue` | 44,100 | 2 | 298,364 | 3664.2278 | — |
| `features/mixer.blue` | 48,000 | 2 | 192,000 | 17732.9803 | — |
| `features/soundObjectLibrary_twelveTone.blue` | 44,100 | 2 | 872,846 | 17825.2639 | Jython |
| `general/clojure-piano-phase.blue` | 48,000 | 2 | 8,493,120 | 1.0992585 | Csound |
| `general/patternsLayerGroupExample.blue` | 44,100 | 2 | 4,226,448 | 1.02164745 | Csound |
| `noteProcessors/pythonProcessor.blue` | 48,000 | 2 | 96,000 | 9993.03486 | Jython |
| `pieces/brianWong/FMbot-00.blue` | 44,100 | 2 | 5,380,200 | 21204.2761 | Csound |
| `pieces/brianWong/Falltan.blue` | 48,000 | 2 | 4,651,650 | 0.508263705 | Csound |
| `pieces/brianWong/Pythongorean Wanderers.blue` | 44,100 | 2 | 2,712,160 | 14570.9265 | Jython |
| `pieces/brianWong/Slendronica#1.blue` | 44,100 | 2 | 5,916,000 | 43465.7561 | Jython |
| `pieces/brianWong/Tintinnabulation#1.blue` | 44,100 | 2 | 8,463,800 | 12456.0426 | — |
| `pieces/brianWong/Tintinnabulation#2.blue` | 44,100 | 2 | 8,459,600 | 17533.9376 | — |
| `pieces/brianWong/TritiumTea.blue` | 48,000 | 2 | 7,080,000 | 0.430101718 | — |
| `pieces/brianWong/Tutunwun.blue` | 24,000 | 2 | 3,143,678 | 0.970762646 | Jython |
| `pieces/brianWong/syzygr/syzygyr.blue` | 24,000 | 2 | 2,088,000 | 1.25101605 | — |
| `pieces/daveSeidel/01_theGeminiNebula/GeminiNebula.blue` | 48,000 | 2 | 21,600,000 | 25523.0479 | — |
| `pieces/daveSeidel/02_timewaveCanon/TimewaveCanon.blue` | 44,100 | 2 | 13,190,608 | 7988.46175 | — |
| `pieces/daveSeidel/03_Owllight/Owllight.blue` | 44,100 | 2 | 18,522,000 | 19573.5177 | Jython |
| `pieces/daveSeidel/04_Palimpsest/Palimpsest.blue` | 44,100 | 2 | 28,797,300 | 23013.6881 | Jython |
| `pieces/daveSeidel/05_Aurora/Aurora.blue` | 44,100 | 2 | 8,114,400 | 9594.68311 | — |
| `pieces/daveSeidel/06_SecondSleep/SecondSleep.blue` | 44,100 | 2 | 20,878,200 | 27288.5691 | — |
| `pieces/daveSeidel/07_UnstillLight/UnstillLight.blue` | 44,100 | 2 | 20,682,900 | 31439.5956 | — |
| `pieces/daveSeidel/08_herald/Herald.blue` | 44,100 | 2 | 42,468,300 | 35117.9109 | Csound |
| `pieces/daveSeidel/09_gyre/Gyre.blue` | 44,100 | 2 | 36,338,400 | 0.959055914 | — |
| `pieces/daveSeidel/10_CloudStudies/centaur-pelog_cloud_study.blue` | 41,000 | 2 | 14,555,000 | 1.10455764 | — |
| `pieces/daveSeidel/10_CloudStudies/meta-slendro_cloud_study_1.blue` | 41,000 | 2 | 14,432,000 | 1.2385517 | — |
| `pieces/daveSeidel/10_CloudStudies/meta-slendro_cloud_study_2.blue` | 41,000 | 2 | 14,432,000 | 1.29513418 | — |
| `pieces/daveSeidel/11_DriftStudyIII/DriftStudyIII.blue` | 44,100 | 2 | 18,654,300 | 0.85494727 | — |
| `pieces/daveSeidel/12_AnsibleCathedral/ansible_cathedral.blue` | 44,100 | 2 | 21,520,800 | 0.918494982 | Csound |
| `pieces/daveSeidel/13_Triune/disquiet0062-lifeofsine.blue` | 96,000 | 2 | 23,040,000 | 0.875907733 | — |
| `pieces/stevenYi/01_onTheSensationsOfTone/onTheSensationsOfTone_final.blue` | 48,000 | 2 | 17,296,000 | 16093.7508 | Jython |
| `pieces/stevenYi/02_etude/etude_part1.blue` | 48,000 | 2 | 16,548,000 | 17252.0265 | Jython |
| `pieces/stevenYi/02_etude/etude_part2.blue` | 48,000 | 2 | 13,896,000 | 25168.3009 | Jython |
| `pieces/stevenYi/02_etude/etude_part3.blue` | 48,000 | 2 | 12,240,000 | 14857.2147 | Jython |
| `pieces/stevenYi/02_etude/etude_part4.blue` | 48,000 | 2 | 14,088,000 | 35995.0918 | Jython |
| `pieces/stevenYi/03_distantStars/distantStars.blue` | 48,000 | 2 | 15,856,000 | 20261.8031 | Jython |
| `pieces/stevenYi/04_phenomena/phenomena.blue` | 48,000 | 2 | 18,506,000 | 25943.0678 | Jython |
| `pieces/stevenYi/05_reminiscences/reminiscences.blue` | 44,100 | 2 | 14,181,830 | 19254.5368 | Jython |
| `pieces/stevenYi/06_theLivingOcean/the_living_ocean.blue` | 44,100 | 2 | 13,932,480 | 0.303790719 | Csound, Jython |
| `pieces/stevenYi/07_timeSphere/timeSphere.blue` | 44,100 | 2 | 18,676,352 | 0.707892274 | Csound, Jython |
| `pieces/stevenYi/08_transit/transit.blue` | 44,100 | 2 | 2,332,672 | 0.512389466 | Csound |
| `pieces/stevenYi/09_hidden_laws/hidden_laws.blue` | 44,100 | 2 | 20,945,152 | 0.536394805 | Clojure |
| `scripting/feldman.blue` | 48,000 | 2 | 1,948,800 | 6901.26865 | Jython |
| `scripting/mikelsonPmask.blue` | 44,100 | 2 | 1,325,067 | 67500.7029 | — |
| `soundObjects/clojureSoundObject.blue` | 44,100 | 2 | 1,336,096 | 0.821114201 | Csound |
| `soundObjects/external_AthenaCL1.blue` | 48,000 | 2 | 2,098,048 | 3.9224888 | Python |
| `soundObjects/external_AthenaCL2.blue` | 48,000 | 2 | 1,085,824 | 2.65774307 | Python |
| `soundObjects/external_AthenaCL3.blue` | 48,000 | 2 | 1,008,000 | 0.534606613 | Python |
| `soundObjects/external_AthenaCL4.blue` | 48,000 | 2 | 1,920,032 | 0.842039839 | Python |
| `soundObjects/external_commonMusic.blue` | 44,100 | 2 | 3,156,596 | 50170.6782 | — |
| `soundObjects/external_commonMusic2.blue` | 44,100 | 2 | 793,800 | 2457.51812 | — |
| `soundObjects/external_commonMusic3.blue` | 44,100 | 2 | 441,000 | 30502.0443 | — |
| `soundObjects/external_ngen1a.blue` | 48,000 | 2 | 961,536 | 25917.6197 | — |
| `soundObjects/external_ngen1b.blue` | 48,000 | 2 | 961,536 | 33789.5363 | — |
| `soundObjects/lineObject2.blue` | 44,100 | 2 | 914,386 | 10360.2325 | — |
| `soundObjects/line_object_audio_machine.blue` | 44,100 | 2 | 385,186 | 16257.1768 | — |
| `soundObjects/patternObject.blue` | 48,000 | 2 | 622,700 | 19200.4296 | — |
| `soundObjects/pianoRoll.blue` | 44,100 | 2 | 705,600 | 14894.0267 | — |
| `soundObjects/score_machine.blue` | 44,100 | 2 | 310,770 | 10611.9906 | — |
| `soundObjects/score_machine_2.blue` | 44,100 | 2 | 1,496,752 | 24158.5561 | Jython |
| `soundObjects/tracker.blue` | 48,000 | 2 | 2,160,000 | 33630.8295 | — |
| `techniques/pvoc.blue` | 48,000 | 2 | 1,570,496 | 19329.2071 | — |
| `techniques/pvoc2_audio_machine.blue` | 48,000 | 2 | 1,066,880 | 38228.0141 | — |
| `techniques/surfaces.blue` | 48,000 | 2 | 2,605,328 | 28225.1928 | Jython |
| `techniques/tapePiece.blue` | 44,100 | 2 | 366,369 | 36867.5665 | — |
| `techniques/twelveTone.blue` | 48,000 | 2 | 950,036 | 17837.752 | Jython |
