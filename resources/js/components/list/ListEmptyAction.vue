<script setup lang="ts">
import Button from '../ui/Button.vue'
import { useListContext } from './context'
import type { ListHeaderAction } from './types'

/**
 * The call to action of an empty list: the first YAML header action, opening
 * the same modal or calling the same method as the header button.
 */
defineProps<{ action: ListHeaderAction }>()

const { run } = useListContext()
</script>

<template>
    <div class="mt-4 flex justify-center">
        <Button variant="primary" :icon="action.heroicon ?? 'plus'" class="h-8" @click.prevent="run(action.target)">
            {{ action.label }}
        </Button>
    </div>
</template>
