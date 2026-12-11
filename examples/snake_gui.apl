include >> winABS
include >> random
include >> timer

AVInt BOARD_COLUMNS = 20
AVInt BOARD_ROWS = 15
AVInt BOARD_CELLS = BOARD_COLUMNS * BOARD_ROWS
AVInt CELL_SIZE = 24
AVInt CELL_GAP = 3
AVInt CELL_INNER = CELL_SIZE - CELL_GAP * 2
AVInt BOARD_X = 32
AVInt BOARD_Y = 24
AVInt BOARD_WIDTH = BOARD_COLUMNS * CELL_SIZE
AVInt BOARD_HEIGHT = BOARD_ROWS * CELL_SIZE
AVInt LOOP_LIMIT = 100000

func AVInt snake_index(AVInt row, AVInt column) {
  return row * BOARD_COLUMNS + column
}

func anys VTime snake_food_index(anys VTime occupied, AVInt seed) {
  AVInt start = std::int(random::integer(seed, 0, BOARD_CELLS - 1))
  if start == NONE {
    return NONE
  }

  AVInt offset = 0
  while (offset < BOARD_CELLS)(1000) {
    AVInt candidate = (start + offset) % BOARD_CELLS
    if std::get(occupied, candidate) != true {
      return candidate
    }
    offset++
  } limit {
    fail "food placement exceeded its iteration limit"
  }
  return NONE
}

func AVStr snake_clock_text(AVInt elapsed) {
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
    return(ERR=["snake_gui.apl requires Windows"][1])
  }

  AVStr class_name = std::join(["APL.Snake.", std::str(winABS.current_process_id())], "")
  VTime callback = windows::create_callback(windows.CALLBACK_WNDPROC_DEFAULT, 0)
  if callback == NONE {
    return(ERR=["cannot allocate window callback"][1])
  }
  if winABS.register_window_class(class_name, callback) != true {
    windows::destroy_callback(callback)
    return(ERR=["RegisterClassExW failed"][1])
  }

  AVInt window_width = 560
  AVInt window_height = 490
  VTime window = winABS.create_callback_surface(class_name, "APL Snake", window_width, window_height)
  if window == 0 {
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["CreateWindowExW failed"][1])
  }

  VTime score_label = winABS.create_label(window, "Score: 0", BOARD_X, 395, 160, 24)
  if score_label == 0 {
    winABS.destroy(window)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create score label"][1])
  }
  VTime time_label = winABS.create_label(window, "Time: 00:00", 220, 395, 150, 24)
  if time_label == 0 {
    winABS.destroy(window)
    windows::retire(score_label)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create timer label"][1])
  }
  VTime status_label = winABS.create_label(window, "Arrows: steer  Space: pause  Enter: restart", BOARD_X, 430, 440, 24)
  if status_label == 0 {
    winABS.destroy(window)
    windows::retire(score_label)
    windows::retire(time_label)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not create status label"][1])
  }

  if winABS.set_timer(window, 1, 150) != true {
    winABS.destroy(window)
    windows::retire(score_label)
    windows::retire(time_label)
    windows::retire(status_label)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not start the game timer"][1])
  }
  if winABS.set_timer(window, 2, 1000) != true {
    winABS.kill_timer(window, 1)
    winABS.destroy(window)
    windows::retire(score_label)
    windows::retire(time_label)
    windows::retire(status_label)
    winABS.unregister_window_class(class_name)
    windows::destroy_callback(callback)
    return(ERR=["could not start the display timer"][1])
  }

  VTime snake = []
  VTime occupied = []
  AVInt initialize_cell = 0
  AVInt reset_cell = 0
  while (initialize_cell < BOARD_CELLS)(LOOP_LIMIT) {
    std::add(snake, NONE)
    std::add(occupied, false)
    initialize_cell++
  } limit {
    fail "snake board initialization exceeded its iteration limit"
  }

  AVInt head_slot = 0
  AVInt snake_length = 3
  AVInt initial_head = snake_index(BOARD_ROWS / 2, BOARD_COLUMNS / 2)
  AVInt initial_body_one = snake_index(BOARD_ROWS / 2, BOARD_COLUMNS / 2 - 1)
  AVInt initial_body_two = snake_index(BOARD_ROWS / 2, BOARD_COLUMNS / 2 - 2)
  std::set(snake, 0, initial_head)
  std::set(snake, 1, initial_body_one)
  std::set(snake, 2, initial_body_two)
  std::set(occupied, initial_head, true)
  std::set(occupied, initial_body_one, true)
  std::set(occupied, initial_body_two, true)

  AVInt direction = 1
  AVInt pending_direction = 1
  AVInt score = 0
  AVInt food_seed = winABS.current_process_id()
  AVInt elapsed_offset = 0
  AVInt food = std::int(snake_food_index(occupied, food_seed))
  AVBool started = false
  AVBool paused = false
  AVBool finished = false

  AVInt background = winABS.rgb(16, 23, 36)
  AVInt board_color = winABS.rgb(29, 43, 58)
  AVInt grid_color = winABS.rgb(40, 56, 70)
  AVInt body_color = winABS.rgb(64, 190, 115)
  AVInt head_color = winABS.rgb(132, 235, 142)
  AVInt food_color = winABS.rgb(247, 91, 87)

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
        List rectangles = []
        std::add(rectangles, [BOARD_X, BOARD_Y, BOARD_WIDTH, BOARD_HEIGHT, board_color])

        AVInt grid_column = 0
        while (grid_column <= BOARD_COLUMNS)(1000) {
          AVInt grid_x = BOARD_X + grid_column * CELL_SIZE
          std::add(rectangles, [grid_x, BOARD_Y, 1, BOARD_HEIGHT, grid_color])
          grid_column++
        } limit {
          fail "vertical grid rendering exceeded its iteration limit"
        }

        AVInt grid_row = 0
        while (grid_row <= BOARD_ROWS)(1000) {
          AVInt grid_y = BOARD_Y + grid_row * CELL_SIZE
          std::add(rectangles, [BOARD_X, grid_y, BOARD_WIDTH, 1, grid_color])
          grid_row++
        } limit {
          fail "horizontal grid rendering exceeded its iteration limit"
        }

        AVInt snake_segment = 1
        while (snake_segment < snake_length)(1000) {
          AVInt segment_slot = (head_slot + snake_segment) % BOARD_CELLS
          AVInt segment_cell = std::int(std::get(snake, segment_slot))
          AVInt segment_row = segment_cell / BOARD_COLUMNS
          AVInt segment_column = segment_cell % BOARD_COLUMNS
          AVInt segment_x = BOARD_X + segment_column * CELL_SIZE + CELL_GAP
          AVInt segment_y = BOARD_Y + segment_row * CELL_SIZE + CELL_GAP
          std::add(rectangles, [segment_x, segment_y, CELL_INNER, CELL_INNER, body_color])
          snake_segment++
        } limit {
          fail "snake-body rendering exceeded its iteration limit"
        }

        AVInt head_cell = std::int(std::get(snake, head_slot))
        AVInt head_row = head_cell / BOARD_COLUMNS
        AVInt head_column = head_cell % BOARD_COLUMNS
        AVInt head_x = BOARD_X + head_column * CELL_SIZE + CELL_GAP
        AVInt head_y = BOARD_Y + head_row * CELL_SIZE + CELL_GAP
        std::add(rectangles, [head_x, head_y, CELL_INNER, CELL_INNER, head_color])

        if finished != true {
          AVInt food_row = food / BOARD_COLUMNS
          AVInt food_column = food % BOARD_COLUMNS
          AVInt food_x = BOARD_X + food_column * CELL_SIZE + CELL_GAP
          AVInt food_y = BOARD_Y + food_row * CELL_SIZE + CELL_GAP
          std::add(rectangles, [food_x, food_y, CELL_INNER, CELL_INNER, food_color])
        }

        winABS.paint_backbuffer_rectangles(window, width, height, background, rectangles)
      }
    }

    if message == windows.WM_KEYDOWN {
      AVInt key = winABS.key_code(event)
      if finished != true {
        AVBool movement_key = false
        if key == windows.VK_UP {
          if direction != 2 {
            pending_direction = 0
          }
          movement_key = true
        }
        if key == windows.VK_RIGHT {
          if direction != 3 {
            pending_direction = 1
          }
          movement_key = true
        }
        if key == windows.VK_DOWN {
          if direction != 0 {
            pending_direction = 2
          }
          movement_key = true
        }
        if key == windows.VK_LEFT {
          if direction != 1 {
            pending_direction = 3
          }
          movement_key = true
        }
        if movement_key == true {
          if started != true {
            elapsed_offset = std::int(timer::return_timer("s"))
            timer::start_timer()
            started = true
            winABS.set_text(status_label, "Arrows: steer  Space: pause  Enter: restart")
          }
        }
      } else {
        if key == windows.VK_RETURN {
          reset_cell = 0
          while (reset_cell < BOARD_CELLS)(LOOP_LIMIT) {
            std::set(snake, reset_cell, NONE)
            std::set(occupied, reset_cell, false)
            reset_cell++
          } limit {
            fail "snake restart exceeded its iteration limit"
          }

          head_slot = 0
          snake_length = 3
          initial_head = snake_index(BOARD_ROWS / 2, BOARD_COLUMNS / 2)
          initial_body_one = snake_index(BOARD_ROWS / 2, BOARD_COLUMNS / 2 - 1)
          initial_body_two = snake_index(BOARD_ROWS / 2, BOARD_COLUMNS / 2 - 2)
          std::set(snake, 0, initial_head)
          std::set(snake, 1, initial_body_one)
          std::set(snake, 2, initial_body_two)
          std::set(occupied, initial_head, true)
          std::set(occupied, initial_body_one, true)
          std::set(occupied, initial_body_two, true)
          direction = 1
          pending_direction = 1
          score = 0
          food_seed += 1
          food = std::int(snake_food_index(occupied, food_seed))
          started = false
          paused = false
          finished = false
          winABS.set_text(score_label, "Score: 0")
          winABS.set_text(time_label, "Time: 00:00")
          winABS.set_text(status_label, "Arrows: steer  Space: pause  Enter: restart")
          winABS.invalidate(window, false)
        }
      }
    }

    if message == windows.WM_KEYUP {
      AVInt released_key = winABS.key_code(event)
      if released_key == windows.VK_SPACE {
        if started == true {
          if finished != true {
            if paused == true {
              timer::start_timer()
              paused = false
              winABS.set_text(status_label, "Arrows: steer  Space: pause  Enter: restart")
            } else {
              timer::stop_timer()
              paused = true
              winABS.set_text(status_label, "Paused  -  press Space to continue")
            }
          }
        }
      }
    }

    if winABS.is_timer_event(event, window, 1) {
      if (started == true) and (paused != true) {
        if finished != true {
          direction = pending_direction
          AVInt head = std::int(std::get(snake, head_slot))
          AVInt next_row = head / BOARD_COLUMNS
          AVInt next_column = head % BOARD_COLUMNS
          if direction == 0 {
            next_row--
          }
          if direction == 1 {
            next_column++
          }
          if direction == 2 {
            next_row++
          }
          if direction == 3 {
            next_column--
          }

          AVBool crashed = false
          if (next_row < 0) or (next_row >= BOARD_ROWS) {
            crashed = true
          }
          if (next_column < 0) or (next_column >= BOARD_COLUMNS) {
            crashed = true
          }

          if crashed != true {
            AVInt next_cell = snake_index(next_row, next_column)
            AVBool eating = next_cell == food
            AVInt tail_slot = (head_slot + snake_length - 1) % BOARD_CELLS
            AVInt tail_cell = std::int(std::get(snake, tail_slot))
            AVBool occupied_cell = std::get(occupied, next_cell)
            if occupied_cell == true {
              if eating == true {
                crashed = true
              } else {
                if next_cell != tail_cell {
                  crashed = true
                }
              }
            }

            if crashed != true {
              AVInt next_head_slot = (head_slot + BOARD_CELLS - 1) % BOARD_CELLS
              if eating == true {
                snake_length++
              } else {
                std::set(occupied, tail_cell, false)
                std::set(snake, tail_slot, NONE)
              }
              std::set(snake, next_head_slot, next_cell)
              std::set(occupied, next_cell, true)
              head_slot = next_head_slot

              if eating == true {
                score++
                winABS.set_text(score_label, std::join(["Score: ", std::str(score)], ""))
                food_seed += 1
                food = std::int(snake_food_index(occupied, food_seed))
                if food == NONE {
                  finished = true
                  timer::stop_timer()
                  winABS.set_text(status_label, "You win!  Press Enter to play again")
                }
              }
            }
          }

          if crashed == true {
            finished = true
            timer::stop_timer()
            winABS.set_text(status_label, "Game over  -  press Enter to restart")
          }
          winABS.invalidate(window, false)
        }
      }
    }

    if winABS.is_timer_event(event, window, 2) {
      if started == true {
        if paused != true {
          if finished != true {
            AVInt elapsed = std::int(timer::return_timer("s")) - elapsed_offset
            winABS.set_text(time_label, snake_clock_text(elapsed))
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
  windows::retire(status_label)
  winABS.unregister_window_class(class_name)
  windows::destroy_callback(callback)

  if std::get(step, 0) == -1 {
    return(ERR=["GetMessageW failed"][1])
  }
  return 0
}
