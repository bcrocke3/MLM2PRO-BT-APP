# Spoken Shot Stats (Voice)

After each shot the app can say the key numbers out loud, so you do not have to walk over and read a screen. It can also remind you when the launch monitor is not armed. The voice is part of the app: there is nothing extra to install or run, and it needs no internet connection.

With the default settings a shot sounds like this: *"Ball speed 112. Carry 148. Total 161."*

## Turning it on and off

- **Settings** -> **Voice** -> **Turn voice on (shot stats and reminders)**. It is on by default.
- The **speaker button** in the Home bar is the same switch. It is filled and shows sound waves while the voice is on, and is crossed out while it is off.

Turning the voice off stops it at once, even mid-sentence. While it is off nothing is spoken, the reminder included; your other voice settings keep their values.

## What is read

Tick the stats you want under **Stats to read**. They are always read in this order, and one the shot does not have is skipped (never read as zero):

Club, ball speed, club speed, smash factor, carry distance, total distance, distance offline ("12 right", "3 left", "on line"), launch angle, spin, peak height.

Units are not spoken. Under **Distances in**, pick the unit your simulator shows (yards or meters) so the numbers match the screen.

## When it speaks

- **With OpenGolfSim:** the voice waits until the ball has stopped, then reads the carry, total, offline and height OpenGolfSim itself reported. The app listens to OpenGolfSim's result feed (port 3111 on the simulator's computer) for this; shots still travel through the OpenConnect plugin as before.
- **Without a simulator, or with one that reports no results:** the shot is read as soon as its numbers are in the app. Distances are then the launch monitor's own, where it measures them.
- **A shot that could not be read:** *"Shot not read"*, right away.
- A new shot always replaces a readout that is still playing. Putts, past shots and opening the app are never read.

## Reminder to arm

*"Not armed. Click ARM before you swing."* plays once when the launch monitor and the simulator are both connected and the launch monitor has stayed unarmed for 10 seconds. It stays quiet during the short pause after a shot and while you are lining up the unit, and does not play again until the unit has been armed and become unarmed again. **Remind me to arm** turns it off on its own.

## How it sounds

**Wording** (names and numbers, or numbers only), **Voice** (the voices installed on the computer), **Volume** and **Speaking speed** are on the same page. **Test voice** reads a sample shot with the settings as they are; **Reset voice settings** puts every default back.

The voice plays through whichever speaker the computer is using. If no speaker is found, the Voice page says so; shots still go to the simulator.

- **Windows:** the built-in Windows voices.
- **macOS:** the built-in `say` voices.
- **Linux:** needs `espeak-ng` (or `espeak`) installed.
