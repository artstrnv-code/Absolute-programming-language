include >> winABS
include >> timer

AVInt VIEW_X = 20
AVInt VIEW_Y = 20
AVInt VIEW_WIDTH = 600
AVInt VIEW_HEIGHT = 380
AVInt LEVEL_WIDTH = 2600
AVInt GROUND_Y = 360
AVInt PLAYER_WIDTH = 24
AVInt PLAYER_HEIGHT = 30
AVInt PLAYER_SPEED = 4
AVInt JUMP_SPEED = 16
AVInt GRAVITY = 1
AVInt TERMINAL_SPEED = 18
AVInt LOOP_LIMIT = 100000

func AVBool platformer_overlaps(AVInt first_x, AVInt first_y, AVInt first_width, AVInt first_height, AVInt second_x, AVInt second_y, AVInt second_width, AVInt second_height) {
  if (first_x < second_x + second_width) and (first_x + first_width > second_x) {
    if (first_y < second_y + second_height) and (first_y + first_height > second_y) {
      return true
    }
  }
  return false
}

func AVStr platformer_clock_text(AVInt elapsed) {
  AVInt minutes = elapsed / 60
  AVInt seconds = elapsed % 60
  AVStr minute_text = std::str(minutes)
  AVStr second_text = std::str(seconds)
  if minutes < 10 {
    minute_text = std::join(["0", minute_text], "")
  }
  if seconds < 10 {
    second_text = std::join(["0", second_text], "")
  }
  return std::join(["Time: ", minute_text, ":", second_text], "")
}

AVInt std::main() {
  if winABS.available() != true {
    return(ERR=["platformer_gui.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.Platformer.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate window callback"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  VTime window = winABS.create_callback_surface(class_name, "APL Platformer", 660, 540)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }

  VTime score_label = winABS.create_label(window, "Coins: 0", VIEW_X, 420, 140, 24)
  if score_label == 0 {
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create score label"][1])
  }
  VTime time_label = winABS.create_label(window, "Time: 00:00", 190, 420, 150, 24)
  if time_label == 0 {
    winABS.destroy(window)
    windows::retire(score_label)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create timer label"][1])
  }
  VTime lives_label = winABS.create_label(window, "Lives: 3", 390, 420, 130, 24)
  if lives_label == 0 {
    winABS.destroy(window)
    windows::retire(score_label)
    windows::retire(time_label)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create lives label"][1])
  }
  VTime status_label = winABS.create_label(window, "Arrows: move  Space: jump  P: pause  Enter: restart", VIEW_X, 465, 560, 24)
  if status_label == 0 {
    winABS.destroy(window)
    windows::retire(score_label)
    windows::retire(time_label)
    windows::retire(lives_label)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create status label"][1])
  }

  if winABS.set_timer(window, 1, 16) != true {
    winABS.destroy(window)
    windows::retire(score_label)
    windows::retire(time_label)
    windows::retire(lives_label)
    windows::retire(status_label)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not start the physics timer"][1])
  }
  if winABS.set_timer(window, 2, 1000) != true {
    winABS.kill_timer(window, 1)
    winABS.destroy(window)
    windows::retire(score_label)
    windows::retire(time_label)
    windows::retire(lives_label)
    windows::retire(status_label)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not start the display timer"][1])
  }

  List platforms = [
    [0, 360, 360, 20],
    [420, 320, 140, 12],
    [630, 280, 130, 12],
    [820, 360, 300, 20],
    [870, 315, 120, 12],
    [1060, 270, 140, 12],
    [1300, 360, 300, 20],
    [1360, 315, 140, 12],
    [1590, 280, 150, 12],
    [1800, 360, 800, 20],
    [1900, 310, 140, 12],
    [2130, 260, 160, 12]
  ]
  List spikes = [
    [270, 336, 30, 24],
    [1040, 336, 30, 24],
    [1480, 336, 30, 24],
    [1950, 336, 30, 24]
  ]
  List coins = [
    [210, 305],
    [485, 270],
    [695, 230],
    [935, 265],
    [1130, 220],
    [1430, 275],
    [1660, 230],
    [1980, 270],
    [2210, 210],
    [2390, 315]
  ]
  List collected = []
  AVInt coin_init = 0
  while (coin_init < std::len(coins))(1000) {
    std::add(collected, false)
    coin_init++
  } limit {
    fail "coin initialization exceeded its iteration limit"
  }

  AVInt player_x = 48
  AVInt player_y = GROUND_Y - PLAYER_HEIGHT
  AVInt vertical_velocity = 0
  AVInt camera_x = 0
  AVInt score = 0
  AVInt lives = 3
  AVInt elapsed_offset = 0
  AVInt goal_x = LEVEL_WIDTH - 70
  AVInt goal_y = GROUND_Y - 80
  AVBool grounded = true
  AVBool move_left = false
  AVBool move_right = false
  AVBool started = false
  AVBool paused = false
  AVBool finished = false

  AVInt background = winABS.rgb(14, 21, 34)
  AVInt sky_color = winABS.rgb(35, 57, 78)
  AVInt platform_color = winABS.rgb(113, 83, 61)
  AVInt spike_color = winABS.rgb(234, 73, 78)
  AVInt coin_color = winABS.rgb(247, 200, 74)
  AVInt player_color = winABS.rgb(90, 205, 235)
  AVInt goal_color = winABS.rgb(94, 210, 135)

  winABS.show(window)
  VTime step = winABS.wait_callback(callback)
  while (std::get(step, 0) == 1)(LOOP_LIMIT) {
    VTime event = std::get(step, 1)
    AVInt message = std::int(std::get(event, 1))

    if message == windows.WM_PAINT {
      VTime size = winABS.client_size(window)
      if size != NONE {
        AVInt width = std::int(std::get(size, 0))
        AVInt height = std::int(std::get(size, 1))
        AVInt render_width = VIEW_X + VIEW_WIDTH
        AVInt render_height = VIEW_Y + VIEW_HEIGHT
        if render_width > width {
          render_width = width
        }
        if render_height > height {
          render_height = height
        }
        List rectangles = []
        std::add(rectangles, [VIEW_X, VIEW_Y, VIEW_WIDTH, VIEW_HEIGHT, sky_color])

        AVInt draw_platform = 0
        while (draw_platform < std::len(platforms))(1000) {
          VTime rendered_platform = std::get(platforms, draw_platform)
          AVInt rendered_platform_x = std::int(std::get(rendered_platform, 0)) - camera_x + VIEW_X
          AVInt rendered_platform_y = std::int(std::get(rendered_platform, 1)) + VIEW_Y
          AVInt rendered_platform_width = std::int(std::get(rendered_platform, 2))
          AVInt rendered_platform_height = std::int(std::get(rendered_platform, 3))
          std::add(rectangles, [rendered_platform_x, rendered_platform_y, rendered_platform_width, rendered_platform_height, platform_color])
          draw_platform++
        } limit {
          fail "platform rendering exceeded its iteration limit"
        }

        AVInt draw_spike = 0
        while (draw_spike < std::len(spikes))(1000) {
          VTime draw_spike_record = std::get(spikes, draw_spike)
          AVInt draw_spike_x = std::int(std::get(draw_spike_record, 0)) - camera_x + VIEW_X
          AVInt draw_spike_y = std::int(std::get(draw_spike_record, 1)) + VIEW_Y
          AVInt draw_spike_width = std::int(std::get(draw_spike_record, 2))
          AVInt draw_spike_height = std::int(std::get(draw_spike_record, 3))
          std::add(rectangles, [draw_spike_x, draw_spike_y, draw_spike_width, draw_spike_height, spike_color])
          draw_spike++
        } limit {
          fail "hazard rendering exceeded its iteration limit"
        }

        AVInt draw_coin = 0
        while (draw_coin < std::len(coins))(1000) {
          if std::get(collected, draw_coin) != true {
            VTime draw_coin_record = std::get(coins, draw_coin)
            AVInt draw_coin_x = std::int(std::get(draw_coin_record, 0)) - camera_x + VIEW_X
            AVInt draw_coin_y = std::int(std::get(draw_coin_record, 1)) + VIEW_Y
            std::add(rectangles, [draw_coin_x - 6, draw_coin_y - 6, 12, 12, coin_color])
          }
          draw_coin++
        } limit {
          fail "coin rendering exceeded its iteration limit"
        }

        AVInt goal_screen_x = goal_x - camera_x + VIEW_X
        AVInt goal_screen_y = goal_y + VIEW_Y
        std::add(rectangles, [goal_screen_x, goal_screen_y, 24, 80, goal_color])

        AVInt player_screen_x = player_x - camera_x + VIEW_X
        AVInt player_screen_y = player_y + VIEW_Y
        std::add(rectangles, [player_screen_x, player_screen_y, PLAYER_WIDTH, PLAYER_HEIGHT, player_color])

        winABS.paint_backbuffer_rectangles(window, render_width, render_height, background, rectangles)
      }
    }

    if message == windows.WM_KEYDOWN {
      AVInt key = winABS.key_code(event)
      if finished != true {
        if key == windows.VK_LEFT {
          move_left = true
          if started != true {
            elapsed_offset = std::int(timer::return_timer("s"))
            timer::start_timer()
            started = true
          }
        }
        if key == windows.VK_RIGHT {
          move_right = true
          if started != true {
            elapsed_offset = std::int(timer::return_timer("s"))
            timer::start_timer()
            started = true
          }
        }
        if key == windows.VK_SPACE {
          if grounded == true {
            vertical_velocity = 0 - JUMP_SPEED
            grounded = false
          }
          if started != true {
            elapsed_offset = std::int(timer::return_timer("s"))
            timer::start_timer()
            started = true
          }
        }
      } else {
        if key == windows.VK_RETURN {
          coin_init = 0
          while (coin_init < std::len(coins))(1000) {
            std::set(collected, coin_init, false)
            coin_init++
          } limit {
            fail "coin reset exceeded its iteration limit"
          }

          player_x = 48
          player_y = GROUND_Y - PLAYER_HEIGHT
          vertical_velocity = 0
          camera_x = 0
          score = 0
          lives = 3
          grounded = true
          move_left = false
          move_right = false
          started = false
          paused = false
          finished = false
          winABS.set_text(score_label, "Coins: 0")
          winABS.set_text(time_label, "Time: 00:00")
          winABS.set_text(lives_label, "Lives: 3")
          winABS.set_text(status_label, "Arrows: move  Space: jump  P: pause  Enter: restart")
          winABS.invalidate(window, false)
        }
      }
    }

    if message == windows.WM_KEYUP {
      AVInt released_key = winABS.key_code(event)
      if released_key == windows.VK_LEFT {
        move_left = false
      }
      if released_key == windows.VK_RIGHT {
        move_right = false
      }
      if released_key == windows.VK_P {
        if started == true {
          if finished != true {
            if paused == true {
              timer::start_timer()
              paused = false
              winABS.set_text(status_label, "Arrows: move  Space: jump  P: pause  Enter: restart")
            } else {
              timer::stop_timer()
              paused = true
              winABS.set_text(status_label, "Paused  -  press P to continue")
            }
          }
        }
      }
    }

    if winABS.is_timer_event(event, window, 1) {
      if (started == true) and (paused != true) {
        if finished != true {
          AVInt previous_player_x = player_x
          AVInt previous_player_y = player_y
          AVInt previous_camera_x = camera_x
          AVInt previous_lives = lives
          AVInt previous_score = score

          AVInt next_x = player_x
          if move_left == true {
            if move_right != true {
              next_x -= PLAYER_SPEED
            }
          }
          if move_right == true {
            if move_left != true {
              next_x += PLAYER_SPEED
            }
          }
          if next_x < 0 {
            next_x = 0
          }
          if next_x > LEVEL_WIDTH - PLAYER_WIDTH {
            next_x = LEVEL_WIDTH - PLAYER_WIDTH
          }

          AVInt horizontal_platform = 0
          while (horizontal_platform < std::len(platforms))(1000) {
            VTime horizontal_record = std::get(platforms, horizontal_platform)
            AVInt horizontal_platform_x = std::int(std::get(horizontal_record, 0))
            AVInt horizontal_platform_y = std::int(std::get(horizontal_record, 1))
            AVInt horizontal_platform_width = std::int(std::get(horizontal_record, 2))
            AVInt horizontal_platform_height = std::int(std::get(horizontal_record, 3))
            if platformer_overlaps(next_x, player_y, PLAYER_WIDTH, PLAYER_HEIGHT, horizontal_platform_x, horizontal_platform_y, horizontal_platform_width, horizontal_platform_height) {
              if next_x < player_x {
                next_x = horizontal_platform_x + horizontal_platform_width
              }
              if next_x > player_x {
                next_x = horizontal_platform_x - PLAYER_WIDTH
              }
            }
            horizontal_platform++
          } limit {
            fail "horizontal collision checks exceeded their iteration limit"
          }
          player_x = next_x

          AVInt old_y = player_y
          if vertical_velocity < TERMINAL_SPEED {
            vertical_velocity += GRAVITY
          }
          AVInt next_y = player_y + vertical_velocity
          grounded = false
          AVInt vertical_platform = 0
          while (vertical_platform < std::len(platforms))(1000) {
            if grounded != true {
              VTime vertical_record = std::get(platforms, vertical_platform)
              AVInt vertical_platform_x = std::int(std::get(vertical_record, 0))
              AVInt vertical_platform_y = std::int(std::get(vertical_record, 1))
              AVInt vertical_platform_width = std::int(std::get(vertical_record, 2))
              AVInt vertical_platform_height = std::int(std::get(vertical_record, 3))
              if platformer_overlaps(player_x, next_y, PLAYER_WIDTH, PLAYER_HEIGHT, vertical_platform_x, vertical_platform_y, vertical_platform_width, vertical_platform_height) {
                if vertical_velocity > 0 {
                  if old_y + PLAYER_HEIGHT <= vertical_platform_y {
                    next_y = vertical_platform_y - PLAYER_HEIGHT
                    vertical_velocity = 0
                    grounded = true
                  }
                }
                if vertical_velocity < 0 {
                  if old_y >= vertical_platform_y + vertical_platform_height {
                    next_y = vertical_platform_y + vertical_platform_height
                    vertical_velocity = 0
                  }
                }
              }
            }
            vertical_platform++
          } limit {
            fail "vertical collision checks exceeded their iteration limit"
          }
          player_y = next_y

          AVBool hit_hazard = false
          AVInt hazard_check = 0
          while (hazard_check < std::len(spikes))(1000) {
            VTime hazard_record = std::get(spikes, hazard_check)
            AVInt hazard_x = std::int(std::get(hazard_record, 0))
            AVInt hazard_y = std::int(std::get(hazard_record, 1))
            AVInt hazard_width = std::int(std::get(hazard_record, 2))
            AVInt hazard_height = std::int(std::get(hazard_record, 3))
            if platformer_overlaps(player_x, player_y, PLAYER_WIDTH, PLAYER_HEIGHT, hazard_x, hazard_y, hazard_width, hazard_height) {
              hit_hazard = true
            }
            hazard_check++
          } limit {
            fail "hazard checks exceeded their iteration limit"
          }
          if player_y > VIEW_HEIGHT + 100 {
            hit_hazard = true
          }

          if hit_hazard == true {
            lives--
            winABS.set_text(lives_label, std::join(["Lives: ", std::str(lives)], ""))
            move_left = false
            move_right = false
            if lives <= 0 {
              finished = true
              timer::stop_timer()
              winABS.set_text(status_label, "Out of lives  -  press Enter to restart")
            } else {
              player_x = 48
              player_y = GROUND_Y - PLAYER_HEIGHT
              vertical_velocity = 0
              grounded = true
              camera_x = 0
              winABS.set_text(status_label, std::join(["Hit!  Lives remaining: ", std::str(lives)], ""))
            }
          }

          if finished != true {
            AVInt coin_check = 0
            while (coin_check < std::len(coins))(1000) {
              if std::get(collected, coin_check) != true {
                VTime check_coin_record = std::get(coins, coin_check)
                AVInt check_coin_x = std::int(std::get(check_coin_record, 0)) - 6
                AVInt check_coin_y = std::int(std::get(check_coin_record, 1)) - 6
                if platformer_overlaps(player_x, player_y, PLAYER_WIDTH, PLAYER_HEIGHT, check_coin_x, check_coin_y, 12, 12) {
                  std::set(collected, coin_check, true)
                  score++
                  winABS.set_text(score_label, std::join(["Coins: ", std::str(score)], ""))
                }
              }
              coin_check++
            } limit {
              fail "coin checks exceeded their iteration limit"
            }

            if player_x + PLAYER_WIDTH >= goal_x {
              finished = true
              timer::stop_timer()
              winABS.set_text(status_label, "Level complete!  Press Enter to play again")
            }
          }

          camera_x = player_x - 200
          if camera_x < 0 {
            camera_x = 0
          }
          if camera_x > LEVEL_WIDTH - VIEW_WIDTH {
            camera_x = LEVEL_WIDTH - VIEW_WIDTH
          }

          AVBool frame_changed = false
          if player_x != previous_player_x {
            frame_changed = true
          }
          if player_y != previous_player_y {
            frame_changed = true
          }
          if camera_x != previous_camera_x {
            frame_changed = true
          }
          if lives != previous_lives {
            frame_changed = true
          }
          if score != previous_score {
            frame_changed = true
          }
          if frame_changed == true {
            winABS.invalidate(window, false)
          }
        }
      }
    }

    if winABS.is_timer_event(event, window, 2) {
      if started == true {
        if paused != true {
          if finished != true {
            AVInt elapsed = std::int(timer::return_timer("s")) - elapsed_offset
            winABS.set_text(time_label, platformer_clock_text(elapsed))
          }
        }
      }
    }

    if message == windows.WM_DESTROY {
      winABS.kill_timer(window, 1)
      winABS.kill_timer(window, 2)
      if started == true {
        if paused != true {
          if finished != true {
            timer::stop_timer()
          }
        }
      }
      winABS.post_quit(0)
    }

    step = winABS.wait_callback(callback)
  } limit {
    fail "window event loop exceeded its iteration limit"
  }

  winABS.release_callback_surface(window)
  windows::retire(score_label)
  windows::retire(time_label)
  windows::retire(lives_label)
  windows::retire(status_label)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)

  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
